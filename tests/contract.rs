use fjell_core::{Reader, Store};
use fjell_http_api::{IdType, Route, Segment};
use fjell_types::{Error, Item, Key, Result, loads};
use http::{Request, Response};
use serde_json::json;
mod support;

fn items() -> Vec<Item> {
    loads(include_str!("../fixtures/items.json")).unwrap()
}
fn route() -> Result<Route> {
    Route::new(vec![
        Segment::new("accounts", "account", IdType::Text)?,
        Segment::new("statements", "statement", IdType::Text)?,
        Segment::new("entries", "entry", IdType::Number)?,
    ])
}
fn response(status: u16, body: &str) -> Result<Response<Vec<u8>>> {
    Ok(Response::builder()
        .status(status)
        .body(body.as_bytes().to_vec())
        .unwrap())
}

#[test]
#[ignore = "run with tests/with-emulator.sh"]
fn real_loopback_storage() -> Result<()> {
    let namespace = support::namespace();
    let entry = &items()[2];
    let other = Key::new("account", "acct-8")?
        .child("statement", "2026-11")?
        .child("entry", 0)?;
    let mut value = entry.data().clone();
    value["key"] = json!(other);
    let foreign = Item::new(value)?;
    let key = entry.key();
    let mut store = emulator(&namespace)?;
    assert!(store.get(key)?.is_none());
    store.create(&foreign)?;
    assert!(store.get(key)?.is_none());
    let mut jobs = vec![];
    for rev in [1, 2] {
        let mut writer = emulator(&namespace)?;
        let row = entry.with_field("revision", json!(rev))?;
        jobs.push(std::thread::spawn(move || match writer.create(&row) {
            Ok(()) => Some(row),
            Err(Error::Duplicate) => None,
            other => panic!("unexpected create outcome {other:?}"),
        }));
    }
    let winners: Vec<_> = jobs.into_iter().filter_map(|j| j.join().unwrap()).collect();
    assert_eq!(winners.len(), 1);
    let winner = &winners[0];
    assert_eq!(store.get(key)?.as_ref(), Some(winner));
    let edited = winner.with_field(
        "details",
        json!({"value":-1.25,"data":[1,true,null,{"x":"ü"}]}),
    )?;
    store.replace(winner, &edited)?;
    assert!(matches!(
        store.replace(winner, winner),
        Err(Error::Conflict)
    ));
    assert!(matches!(store.remove(winner), Err(Error::Conflict)));
    assert_eq!(store.get(key)?.as_ref(), Some(&edited));
    store.remove(&edited)?;
    assert!(store.get(key)?.is_none());
    assert!(matches!(store.remove(&edited), Err(Error::Conflict)));
    assert_eq!(store.get(&other)?, Some(foreign));
    Ok(())
}
use fjell_lib_gcs::Gcs;

fn emulator(namespace: &str) -> Result<impl Store + Send + use<>> {
    let bucket = format!("demo-{namespace}");
    let request = Request::builder()
        .method("POST")
        .uri("/storage/v1/b?project=demo-fjell")
        .header("Content-Type", "application/json")
        .body(json!({"name":bucket}).to_string().into_bytes())
        .unwrap();
    let status = support::send(request)?.status().as_u16();
    assert!(matches!(status, 200 | 201 | 409));
    Gcs::new(&bucket, namespace, route()?, support::send)
}

#[test]
fn object_name_generation_and_access_errors() -> Result<()> {
    let row = &items()[2];
    let mut store = Gcs::new("demo-bucket", "test", route()?, |r| {
        assert_eq!(r.method(), http::Method::POST);
        assert_eq!(
            r.uri(),
            "/upload/storage/v1/b/demo-bucket/o?uploadType=media&name=fjell%2Ftest%2Faccounts%2Facct-7%2Fstatements%2F2026-11%2Fentries%2F0.json&ifGenerationMatch=0"
        );
        response(412, "")
    })?;
    assert_eq!(
        store.object(row.key())?,
        "fjell/test/accounts/acct-7/statements/2026-11/entries/0.json"
    );
    assert!(matches!(store.create(row), Err(Error::Duplicate)));
    assert!(store.replace(row, &items()[0]).is_err());
    let mut denied = Gcs::new("demo-bucket", "test", route()?, |_| {
        response(403, "sensitive")
    })?;
    assert!(matches!(denied.get(row.key()), Err(Error::Http(403))));
    assert!(Gcs::new("../wrong", "test", route()?, support::send).is_err());
    assert!(Gcs::new("demo-bucket", "../wrong", route()?, support::send).is_err());
    Ok(())
}
#[test]
fn changed_generation_is_a_conflict() -> Result<()> {
    let row = &items()[2];
    for delete in [true, false] {
        let mut count = 0;
        let mut store = Gcs::new("demo-bucket", "test", route()?, |r| {
            count += 1;
            match count{
                1=>response(200,&json!({"bucket":"demo-bucket","name":"fjell/test/accounts/acct-7/statements/2026-11/entries/0.json","generation":"17"}).to_string()),
                2=>{
                    assert_eq!(r.uri().query(),Some("alt=media&ifGenerationMatch=17"));
                    response(200,&row.to_json())
                }
                3=>{
                    assert!(r.uri().query().unwrap().ends_with("ifGenerationMatch=17"));
                    response(412,"")
                }
                _=>panic!("unexpected retry")
            }
        })?;
        let result = if delete {
            store.remove(row)
        } else {
            store.replace(row, row)
        };
        assert!(matches!(result, Err(Error::Conflict)));
        assert_eq!(count, 3);
    }
    Ok(())
}
#[test]
fn reject_inconsistent_storage() -> Result<()> {
    for mismatch in [true, false] {
        let mut store = Gcs::new("demo-bucket", "test", route()?, |r| {
            if r.uri().query().is_some() {
                return response(200, &items()[3].to_json());
            }
            let metadata = json!({"bucket": if mismatch {"other"} else {"demo-bucket"},"name":"fjell/test/accounts/acct-7/statements/2026-11/entries/0.json","generation":"17"});
            response(200, &metadata.to_string())
        })?;
        assert!(matches!(
            store.get(items()[2].key()),
            Err(Error::Invalid(_))
        ));
    }
    Ok(())
}

#[test]
#[ignore = "run with tests/with-emulator.sh"]
fn concurrent_changes_are_preserved_by_the_service() -> Result<()> {
    let namespace = support::namespace();
    let row = &items()[2];
    let mut observer = emulator(&namespace)?;
    let mut rival = emulator(&namespace)?;
    for deleting in [false, true] {
        observer.create(row)?;
        let winner = row.with_field("revision", json!(25))?;
        let mut triggered = false;
        let mut store = Gcs::new(
            &format!("demo-{namespace}"),
            &namespace,
            route()?,
            |request| {
                if request.method() != http::Method::GET {
                    assert!(!triggered);
                    // Interleave a real write after the snapshot check and before
                    // the mutation reaches the service.
                    rival.replace(row, &winner)?;
                    triggered = true;
                }
                support::send(request)
            },
        )?;
        let result = if deleting {
            store.remove(row)
        } else {
            store.replace(row, &row.with_field("revision", json!(1))?)
        };
        assert!(
            matches!(result, Err(Error::Conflict)),
            "deleting={deleting} result={result:?}"
        );
        assert!(triggered);
        assert_eq!(observer.get(row.key())?.as_ref(), Some(&winner));
        observer.remove(&winner)?;
    }
    Ok(())
}
