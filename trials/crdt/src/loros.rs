//! Loro: a map from the id of a stroke to one piece of bytes, or to a map of its parts.

use crate::Replica;
use crate::data::{self, Edit, Id, Order, Reader, Thing};
use loro::{Container, ExportMode, Index, LoroDoc, LoroMap, LoroValue, Subscription, UndoManager};
use loro::{ValueOrContainer, VersionVector};
use std::sync::{Arc, Mutex};

pub struct Loro {
    doc: LoroDoc,
    map: LoroMap,
    parts: bool,
    told: Arc<Mutex<Vec<u8>>>,
    changed: Arc<Mutex<Vec<Id>>>,
    undo: Option<UndoManager>,
    _subscriptions: [Subscription; 2],
}

fn bytes(v: Vec<u8>) -> LoroValue {
    LoroValue::Binary(v.into())
}

fn value(v: Option<ValueOrContainer>) -> Option<Arc<Vec<u8>>> {
    match v? {
        ValueOrContainer::Value(LoroValue::Binary(b)) => Some(b.to_vec().into()),
        _ => None,
    }
}

impl Loro {
    fn over(doc: LoroDoc, author: u32, parts: bool) -> Self {
        doc.set_peer_id(author.into()).expect("a free number");
        let map = doc.get_map("s");
        let told = Arc::new(Mutex::new(Vec::new()));
        let changed = Arc::new(Mutex::new(Vec::new()));
        let (t, c) = (told.clone(), changed.clone());
        let local = doc.subscribe_local_update(Box::new(move |b| {
            t.lock().unwrap().extend(b);
            true
        }));
        let events = doc.subscribe_root(Arc::new(move |e| {
            let mut c = c.lock().unwrap();
            for d in &e.events {
                match d.path.get(1) {
                    Some((_, Index::Key(key))) => c.push(Id::from_key(key)),
                    _ => {
                        if let loro::event::Diff::Map(m) = &d.diff {
                            c.extend(m.updated.keys().map(|k| Id::from_key(k)));
                        }
                    }
                }
            }
        }));
        Self {
            undo: None,
            doc,
            map,
            parts,
            told,
            changed,
            _subscriptions: [local, events],
        }
    }

    fn told(&self) -> Vec<u8> {
        self.doc.commit();
        self.changed.lock().unwrap().clear();
        std::mem::take(&mut self.told.lock().unwrap())
    }

    fn read(&self, v: &ValueOrContainer) -> Option<(Order, Thing)> {
        match v {
            ValueOrContainer::Value(LoroValue::Binary(b)) => data::from_whole(b).ok(),
            ValueOrContainer::Container(Container::Map(m)) => {
                let (o, l, s) = (value(m.get("o"))?, value(m.get("l"))?, value(m.get("s"))?);
                let look = data::look(&mut Reader(&l)).ok()?;
                let thing = data::shape(&mut Reader(&s), look).ok()?;
                Some((Order(o.as_slice().into()), thing))
            }
            _ => None,
        }
    }
}

impl Replica for Loro {
    const NAME: &str = "loro";

    fn new(author: u32, parts: bool) -> Self {
        Self::over(LoroDoc::new(), author, parts)
    }

    fn track(&mut self) {
        let mut undo = UndoManager::new(&self.doc);
        undo.set_merge_interval(0);
        self.undo = Some(undo);
    }

    fn change(&mut self, edits: &[Edit]) -> Vec<u8> {
        for e in edits {
            let (Edit::Add(id, ..)
            | Edit::Shape(id, _)
            | Edit::Look(id, _)
            | Edit::Order(id, _)
            | Edit::Remove(id)) = e;
            let key = &id.key();
            if let Edit::Remove(_) = e {
                self.map.delete(key).unwrap();
                continue;
            }
            if let Edit::Add(_, order, t) = e {
                if self.parts {
                    let m = self.map.insert_container(key, LoroMap::new()).unwrap();
                    let mut l = Vec::new();
                    data::put_look(&mut l, &t.look());
                    m.insert("o", bytes(order.0.to_vec())).unwrap();
                    m.insert("l", bytes(l)).unwrap();
                    m.insert("s", bytes(data::shape_bytes(t))).unwrap();
                } else {
                    self.map
                        .insert(key, bytes(data::whole_bytes(order, t)))
                        .unwrap();
                }
                continue;
            }
            let Some(old) = self.map.get(key) else {
                continue;
            };
            if let ValueOrContainer::Container(Container::Map(m)) = &old {
                match e {
                    Edit::Shape(_, t) => m.insert("s", bytes(data::shape_bytes(t))),
                    Edit::Look(_, look) => {
                        let mut l = Vec::new();
                        data::put_look(&mut l, look);
                        m.insert("l", bytes(l))
                    }
                    Edit::Order(_, o) => m.insert("o", bytes(o.0.to_vec())),
                    _ => Ok(()),
                }
                .unwrap();
            } else if let Some(new) = self.read(&old).and_then(|old| crate::edited(old, e)) {
                self.map
                    .insert(key, bytes(data::whole_bytes(&new.0, &new.1)))
                    .unwrap();
            }
        }
        self.told()
    }

    fn receive(&mut self, b: &[u8]) -> Vec<Id> {
        // An undo that changed nothing has nothing to tell.
        if b.is_empty() {
            return Vec::new();
        }
        self.doc.import(b).unwrap();
        // A new stroke is told twice: as a new key, and as a new map.
        let mut ids = std::mem::take(&mut *self.changed.lock().unwrap());
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    fn undo(&mut self) -> Option<Vec<u8>> {
        self.undo.as_mut()?.undo().unwrap();
        Some(self.told())
    }

    fn version(&mut self) -> Vec<u8> {
        self.doc.oplog_vv().encode()
    }

    fn since(&mut self, version: &[u8]) -> Vec<u8> {
        let vv = VersionVector::decode(version).unwrap();
        self.doc.export(ExportMode::updates(&vv)).unwrap()
    }

    fn save(&mut self, short: bool) -> Vec<u8> {
        let mode = if short {
            ExportMode::StateOnly(None)
        } else {
            ExportMode::Snapshot
        };
        self.doc.export(mode).unwrap()
    }

    fn load(b: &[u8], author: u32, parts: bool) -> Self {
        let doc = LoroDoc::new();
        doc.import(b).unwrap();
        Self::over(doc, author, parts)
    }

    fn get(&self, id: Id) -> Option<Arc<Thing>> {
        self.read(&self.map.get(&id.key())?).map(|t| Arc::new(t.1))
    }

    fn all(&self) -> Vec<(Order, Id, Arc<Thing>)> {
        let mut all = Vec::with_capacity(self.map.len());
        self.map.for_each(|k, v| {
            if let Some((o, t)) = self.read(&v) {
                all.push((o, Id::from_key(k), Arc::new(t)));
            }
        });
        all.sort_unstable_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        all
    }
}
