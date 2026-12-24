//! Automerge: a map from the id of a stroke to one piece of bytes, or to a map of its parts.

use crate::Replica;
use crate::data::{self, Edit, Id, Order, Reader, Thing};
use automerge::transaction::Transactable;
use automerge::{
    ActorId, AutoCommit, ChangeHash, ObjId, ObjType, PatchAction, Prop, ROOT, ReadDoc, Value,
};
use std::sync::Arc;

pub struct Automerge {
    doc: AutoCommit,
    map: ObjId,
    parts: bool,
}

impl Automerge {
    fn over(mut doc: AutoCommit, author: u32, parts: bool) -> Self {
        doc.set_actor(ActorId::from(author.to_be_bytes()));
        // Strokes lie in the root itself, so that two who begin at the same time have the same map.
        doc.update_diff_cursor();
        Self {
            doc,
            map: ROOT,
            parts,
        }
    }

    fn part(&self, of: &ObjId, key: &str) -> Option<Vec<u8>> {
        self.doc.get(of, key).unwrap()?.0.into_bytes().ok()
    }

    fn read(&self, v: Value, of: &ObjId) -> Option<(Order, Thing)> {
        if v.is_object() {
            let look = data::look(&mut Reader(&self.part(of, "l")?)).ok()?;
            let thing = data::shape(&mut Reader(&self.part(of, "s")?), look).ok()?;
            return Some((Order(self.part(of, "o")?.into()), thing));
        }
        data::from_whole(v.to_bytes()?).ok()
    }
}

impl Replica for Automerge {
    const NAME: &str = "automerge";

    fn new(author: u32, parts: bool) -> Self {
        Self::over(AutoCommit::new(), author, parts)
    }

    fn change(&mut self, edits: &[Edit]) -> Vec<u8> {
        for e in edits {
            let (Edit::Add(id, ..)
            | Edit::Shape(id, _)
            | Edit::Look(id, _)
            | Edit::Order(id, _)
            | Edit::Remove(id)) = e;
            let key = id.key();
            if let Edit::Remove(_) = e {
                self.doc.delete(&self.map, key).unwrap();
                continue;
            }
            if let Edit::Add(_, order, t) = e {
                if self.parts {
                    let m = self.doc.put_object(&self.map, key, ObjType::Map).unwrap();
                    let mut l = Vec::new();
                    data::put_look(&mut l, &t.look());
                    self.doc.put(&m, "o", order.0.to_vec()).unwrap();
                    self.doc.put(&m, "l", l).unwrap();
                    self.doc.put(&m, "s", data::shape_bytes(t)).unwrap();
                } else {
                    self.doc
                        .put(&self.map, key, data::whole_bytes(order, t))
                        .unwrap();
                }
                continue;
            }
            let Some((old, m)) = self.doc.get(&self.map, &key).unwrap() else {
                continue;
            };
            if old.is_object() {
                match e {
                    Edit::Shape(_, t) => self.doc.put(&m, "s", data::shape_bytes(t)),
                    Edit::Look(_, look) => {
                        let mut l = Vec::new();
                        data::put_look(&mut l, look);
                        self.doc.put(&m, "l", l)
                    }
                    Edit::Order(_, o) => self.doc.put(&m, "o", o.0.to_vec()),
                    _ => Ok(()),
                }
                .unwrap();
            } else if let Some(new) = self.read(old, &m).and_then(|old| crate::edited(old, e)) {
                self.doc
                    .put(&self.map, key, data::whole_bytes(&new.0, &new.1))
                    .unwrap();
            }
        }
        self.doc.commit();
        let told = self
            .doc
            .get_last_local_change()
            .map(|c| c.raw_bytes().to_vec());
        self.doc.update_diff_cursor();
        told.unwrap_or_default()
    }

    fn receive(&mut self, b: &[u8]) -> Vec<Id> {
        // An undo that changed nothing has nothing to tell.
        if b.is_empty() {
            return Vec::new();
        }
        self.doc.load_incremental(b).unwrap();
        let mut ids: Vec<Id> = Vec::new();
        for p in self.doc.diff_incremental() {
            let key = match (p.path.first(), &p.action) {
                (Some((_, Prop::Map(key))), _) => key,
                (None, PatchAction::PutMap { key, .. } | PatchAction::DeleteMap { key }) => key,
                _ => continue,
            };
            let id = Id::from_key(key);
            if ids.last() != Some(&id) {
                ids.push(id);
            }
        }
        ids
    }

    fn version(&mut self) -> Vec<u8> {
        self.doc.get_heads().iter().flat_map(|h| h.0).collect()
    }

    fn since(&mut self, version: &[u8]) -> Vec<u8> {
        let (heads, _) = version.as_chunks::<32>();
        let heads: Vec<_> = heads.iter().map(|h| ChangeHash(*h)).collect();
        self.doc.save_after(&heads)
    }

    /// There is no way to leave the history out but to make a new document, which others cannot merge with.
    fn save(&mut self, short: bool) -> Vec<u8> {
        if short { Vec::new() } else { self.doc.save() }
    }

    fn load(b: &[u8], author: u32, parts: bool) -> Self {
        Self::over(AutoCommit::load(b).unwrap(), author, parts)
    }

    fn get(&self, id: Id) -> Option<Arc<Thing>> {
        let (v, m) = self.doc.get(&self.map, id.key()).unwrap()?;
        self.read(v, &m).map(|t| Arc::new(t.1))
    }

    fn all(&self) -> Vec<(Order, Id, Arc<Thing>)> {
        let mut all = Vec::new();
        for item in self.doc.map_range(&self.map, ..) {
            let (value, id) = (item.value.to_owned(), item.id());
            if let Some((o, t)) = self.read(value.into(), &id) {
                all.push((o, Id::from_key(&item.key), Arc::new(t)));
            }
        }
        all.sort_unstable_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        all
    }
}
