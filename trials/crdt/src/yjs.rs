//! yrs: a map from the id of a stroke to one piece of bytes, or to a map of its parts.

use crate::Replica;
use crate::data::{self, Edit, Id, Order, Reader, Thing};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use yrs::types::{Event, PathSegment};
use yrs::updates::{decoder::Decode, encoder::Encode};
use yrs::{
    Any, DeepObservable, Doc, Map, MapPrelim, MapRef, Out, ReadTxn, StateVector, Transact, Update,
};

pub struct Yrs {
    doc: Doc,
    map: MapRef,
    parts: bool,
    told: Arc<Mutex<Vec<u8>>>,
    changed: Arc<Mutex<Vec<Id>>>,
    undo: Option<yrs::undo::UndoManager<()>>,
}

const MINE: &str = "me";

fn bytes(v: Vec<u8>) -> Any {
    Any::Buffer(v.into())
}

fn part<T: ReadTxn>(m: &MapRef, txn: &T, key: &str) -> Option<Arc<[u8]>> {
    match m.get(txn, key)? {
        Out::Any(Any::Buffer(b)) => Some(b),
        _ => None,
    }
}

fn read<T: ReadTxn>(v: &Out, txn: &T) -> Option<(Order, Thing)> {
    match v {
        Out::Any(Any::Buffer(b)) => data::from_whole(b).ok(),
        Out::YMap(m) => {
            let look = data::look(&mut Reader(&part(m, txn, "l")?)).ok()?;
            let thing = data::shape(&mut Reader(&part(m, txn, "s")?), look).ok()?;
            Some((Order(part(m, txn, "o")?.as_ref().into()), thing))
        }
        _ => None,
    }
}

impl Yrs {
    fn told(&self) -> Vec<u8> {
        self.changed.lock().unwrap().clear();
        std::mem::take(&mut self.told.lock().unwrap())
    }
}

impl Replica for Yrs {
    const NAME: &str = "yrs";

    fn new(author: u32, parts: bool) -> Self {
        // A new number each time. With the old one after loading, the drawings of the others became
        // different ones: what waited for something missing was not counted, and its numbers were given
        // a second time.
        static SESSION: AtomicU64 = AtomicU64::new(0);
        let session = SESSION.fetch_add(1, Relaxed) % (1 << 20);
        let doc = Doc::with_client_id(u64::from(author) | session << 32);
        let map = doc.get_or_insert_map("s");
        let told = Arc::new(Mutex::new(Vec::new()));
        let changed = Arc::new(Mutex::new(Vec::new()));
        let (t, c) = (told.clone(), changed.clone());
        doc.observe_update_v1("told", move |txn, e| {
            // Only what this one did. The rest came from the others.
            if txn.origin().is_some_and(|o| *o != "others".into()) {
                t.lock().unwrap().extend(&e.update);
            }
        })
        .unwrap();
        map.observe_deep("changed", move |txn, events| {
            let mut c = c.lock().unwrap();
            for e in events.iter() {
                let Event::Map(m) = e else { continue };
                match m.path().front() {
                    Some(PathSegment::Key(k)) => c.push(Id::from_key(k)),
                    _ => c.extend(m.keys(txn).keys().map(|k| Id::from_key(k))),
                }
            }
        });
        Self {
            doc,
            map,
            parts,
            told,
            changed,
            undo: None,
        }
    }

    fn track(&mut self) {
        let mut options = yrs::undo::Options::default();
        options.capture_timeout_millis = 0;
        options.tracked_origins.insert(MINE.into());
        let mut undo = yrs::undo::UndoManager::with_options(options);
        undo.expand_scope(&self.doc, &self.map);
        self.undo = Some(undo);
    }

    fn change(&mut self, edits: &[Edit]) -> Vec<u8> {
        let mut txn = self.doc.transact_mut_with(MINE);
        for e in edits {
            let (Edit::Add(id, ..)
            | Edit::Shape(id, _)
            | Edit::Look(id, _)
            | Edit::Order(id, _)
            | Edit::Remove(id)) = e;
            let key = id.key();
            if let Edit::Remove(_) = e {
                self.map.remove(&mut txn, &key);
                continue;
            }
            if let Edit::Add(_, order, t) = e {
                if self.parts {
                    let mut l = Vec::new();
                    data::put_look(&mut l, &t.look());
                    let m = MapPrelim::from([
                        ("o", bytes(order.0.to_vec())),
                        ("l", bytes(l)),
                        ("s", bytes(data::shape_bytes(t))),
                    ]);
                    self.map.insert(&mut txn, key, m);
                } else {
                    self.map
                        .insert(&mut txn, key, bytes(data::whole_bytes(order, t)));
                }
                continue;
            }
            let Some(old) = self.map.get(&txn, &key) else {
                continue;
            };
            if let Out::YMap(m) = &old {
                match e {
                    Edit::Shape(_, t) => _ = m.insert(&mut txn, "s", bytes(data::shape_bytes(t))),
                    Edit::Look(_, look) => {
                        let mut l = Vec::new();
                        data::put_look(&mut l, look);
                        m.insert(&mut txn, "l", bytes(l));
                    }
                    Edit::Order(_, o) => _ = m.insert(&mut txn, "o", bytes(o.0.to_vec())),
                    _ => {}
                }
            } else if let Some(new) = read(&old, &txn).and_then(|old| crate::edited(old, e)) {
                self.map
                    .insert(&mut txn, key, bytes(data::whole_bytes(&new.0, &new.1)));
            }
        }
        drop(txn);
        self.told()
    }

    fn receive(&mut self, b: &[u8]) -> Vec<Id> {
        // An undo that changed nothing has nothing to tell.
        if b.is_empty() {
            return Vec::new();
        }
        let update = Update::decode_v1(b).unwrap();
        self.doc
            .transact_mut_with("others")
            .apply_update(update)
            .unwrap();
        std::mem::take(&mut self.changed.lock().unwrap())
    }

    fn undo(&mut self) -> Option<Vec<u8>> {
        self.undo.as_mut()?.undo_blocking();
        Some(self.told())
    }

    fn version(&mut self) -> Vec<u8> {
        self.doc.transact().state_vector().encode_v1()
    }

    fn since(&mut self, version: &[u8]) -> Vec<u8> {
        let sv = StateVector::decode_v1(version).unwrap();
        self.doc.transact().encode_state_as_update_v1(&sv)
    }

    /// What was overwritten or removed is forgotten at once, only its number stays. So there is no shorter one.
    fn save(&mut self, short: bool) -> Vec<u8> {
        if short {
            return Vec::new();
        }
        let sv = StateVector::default();
        self.doc.transact().encode_state_as_update_v2(&sv)
    }

    fn load(b: &[u8], author: u32, parts: bool) -> Self {
        let new = Self::new(author, parts);
        let update = Update::decode_v2(b).unwrap();
        new.doc
            .transact_mut_with("others")
            .apply_update(update)
            .unwrap();
        *new.changed.lock().unwrap() = Vec::new();
        new.told();
        new
    }

    fn get(&self, id: Id) -> Option<Arc<Thing>> {
        let txn = self.doc.transact();
        read(&self.map.get(&txn, &id.key())?, &txn).map(|t| Arc::new(t.1))
    }

    fn all(&self) -> Vec<(Order, Id, Arc<Thing>)> {
        let txn = self.doc.transact();
        let read = |(k, v): (&str, Out)| {
            let (o, t) = read(&v, &txn)?;
            Some((o, Id::from_key(k), Arc::new(t)))
        };
        let mut all: Vec<_> = self.map.iter(&txn).filter_map(read).collect();
        all.sort_unstable_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        all
    }
}
