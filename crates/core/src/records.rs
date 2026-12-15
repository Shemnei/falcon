//! Immutable pages shared by readers, historical observations and the writer.
//! Mutating a record copies its page of handles and that record only.
use serde::{Deserialize, Serialize, Serializer};
use std::{
    ops::{Index, IndexMut},
    sync::Arc,
};

const PAGE: usize = 256;
type Page<T> = Arc<Vec<Arc<T>>>;

#[derive(Clone, Debug)]
pub struct Records<T>(Arc<Vec<Page<T>>>);

impl<T> Default for Records<T> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<T> Records<T> {
    pub fn len(&self) -> usize {
        self.0
            .last()
            .map_or(0, |p| (self.0.len() - 1) * PAGE + p.len())
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn shared_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub fn find_mut(&mut self, predicate: impl FnMut(&T) -> bool) -> Option<&mut T>
    where
        T: Clone,
    {
        let i = self.iter().position(predicate)?;
        Some(&mut self[i])
    }
    pub fn truncate(&mut self, len: usize) {
        if self.len() <= len {
            return;
        }
        let pages = Arc::make_mut(&mut self.0);
        pages.truncate(len.div_ceil(PAGE));
        if !len.is_multiple_of(PAGE) {
            Arc::make_mut(pages.last_mut().unwrap()).truncate(len % PAGE);
        }
    }
    pub fn iter(&self) -> Iter<'_, T> {
        self.into_iter()
    }
    pub fn get(&self, i: usize) -> Option<&T> {
        self.0.get(i / PAGE)?.get(i % PAGE).map(Arc::as_ref)
    }
    pub fn first(&self) -> Option<&T> {
        self.iter().next()
    }
    pub fn last(&self) -> Option<&T> {
        self.iter().next_back()
    }
    /// Reorder handles, keeping unchanged records shared with prior revisions.
    pub fn sort_by(&mut self, compare: impl Fn(&T, &T) -> std::cmp::Ordering) {
        if self.iter().is_sorted_by(|a, b| compare(a, b).is_le()) {
            return;
        }
        let mut handles: Vec<_> = self.handles().cloned().collect();
        handles.sort_by(|a, b| compare(a, b));
        *self = Self::default();
        for value in handles {
            self.push_shared(value);
        }
    }
    pub fn handles(&self) -> impl Iterator<Item = &Arc<T>> {
        self.0.iter().flat_map(|p| p.iter())
    }
    pub fn handle(&self, i: usize) -> &Arc<T> {
        &self.0[i / PAGE][i % PAGE]
    }
    pub fn push(&mut self, value: T) {
        self.push_shared(Arc::new(value));
    }
    pub fn push_shared(&mut self, value: Arc<T>) {
        let pages = Arc::make_mut(&mut self.0);
        if pages.last().is_none_or(|p| p.len() == PAGE) {
            pages.push(Arc::default());
        }
        Arc::make_mut(pages.last_mut().unwrap()).push(value);
    }
    pub fn replace_shared(&mut self, i: usize, value: Arc<T>) {
        Arc::make_mut(&mut Arc::make_mut(&mut self.0)[i / PAGE])[i % PAGE] = value;
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        let Some(first) = self.iter().position(|v| !keep(v)) else {
            return;
        };
        let mut next = Self::default();
        for (i, v) in self.handles().enumerate() {
            if i < first || (i > first && keep(v)) {
                next.push_shared(v.clone());
            }
        }
        *self = next;
    }
    /// Positions whose identity changed, including the removed tail.
    pub fn changes<'a>(&'a self, old: &'a Self) -> impl Iterator<Item = usize> + 'a {
        let end = if self.shared_with(old) {
            0
        } else {
            self.0.len().max(old.0.len())
        };
        (0..end).filter(|&p| !matches!((self.0.get(p),old.0.get(p)),(Some(a),Some(b)) if Arc::ptr_eq(a,b)))
            .flat_map(move |p| {
                let a = self.0.get(p);
                let b = old.0.get(p);
                let len = a.map_or(0,|v| v.len()).max(b.map_or(0,|v| v.len()));
                (0..len).filter(move |&i| !matches!((a.and_then(|v|v.get(i)),b.and_then(|v|v.get(i))), (Some(x),Some(y)) if Arc::ptr_eq(x,y))).map(move |i| p*PAGE+i)
            })
    }
}
impl<T> Index<usize> for Records<T> {
    type Output = T;
    fn index(&self, i: usize) -> &T {
        &self.0[i / PAGE][i % PAGE]
    }
}
impl<T: Clone> IndexMut<usize> for Records<T> {
    fn index_mut(&mut self, i: usize) -> &mut T {
        let page = Arc::make_mut(&mut Arc::make_mut(&mut self.0)[i / PAGE]);
        Arc::make_mut(&mut page[i % PAGE])
    }
}
impl<T> Extend<T> for Records<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, values: I) {
        for v in values {
            self.push(v);
        }
    }
}
impl<T> FromIterator<T> for Records<T> {
    fn from_iter<I: IntoIterator<Item = T>>(values: I) -> Self {
        let mut result = Self::default();
        result.extend(values);
        result
    }
}
impl<T> From<Vec<T>> for Records<T> {
    fn from(v: Vec<T>) -> Self {
        v.into_iter().collect()
    }
}
impl<T, const N: usize> From<[T; N]> for Records<T> {
    fn from(v: [T; N]) -> Self {
        v.into_iter().collect()
    }
}
#[derive(Clone)]
pub struct Iter<'a, T> {
    records: &'a Records<T>,
    range: std::ops::Range<usize>,
}
impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;
    fn next(&mut self) -> Option<Self::Item> {
        self.range.next().map(|i| &self.records[i])
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.range.size_hint()
    }
}
impl<T> DoubleEndedIterator for Iter<'_, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.range.next_back().map(|i| &self.records[i])
    }
}
impl<T> ExactSizeIterator for Iter<'_, T> {}
impl<'a, T> IntoIterator for &'a Records<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        Iter {
            records: self,
            range: 0..self.len(),
        }
    }
}
impl<T: Serialize> Serialize for Records<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self)
    }
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Records<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Vec::<T>::deserialize(d)?.into())
    }
}
