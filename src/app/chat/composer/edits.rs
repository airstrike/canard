//! The messages that are edited, in every place.

use super::edit::Edit;
use crate::app::chat::place::Place;

/// The edits of every place. The first of a place is in sight there, and the
/// next comes when that is finished: places can become one.
#[derive(Default)]
pub struct Edits(Vec<(Place, Edit)>);

impl Edits {
    /// The places where something is edited.
    pub fn places(&self) -> impl Iterator<Item = &Place> {
        self.0.iter().map(|(place, _)| place)
    }

    /// The edit that is in sight in a place.
    pub fn get(&self, place: &Place) -> Option<&Edit> {
        let mut edits = self.0.iter();
        edits.find(|(at, _)| at == place).map(|(_, edit)| edit)
    }

    /// The edit that is in sight in a place.
    pub fn get_mut(&mut self, place: &Place) -> Option<&mut Edit> {
        let mut edits = self.0.iter_mut();
        edits.find(|(at, _)| at == place).map(|(_, edit)| edit)
    }

    /// All of them.
    pub fn iter(&self) -> impl Iterator<Item = &(Place, Edit)> {
        self.0.iter()
    }

    /// All of them, to be changed.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&Place, &mut Edit)> {
        self.0.iter_mut().map(|(place, edit)| (&*place, edit))
    }

    /// Bring an edit in sight in a place.
    pub fn show(&mut self, place: Place, edit: Edit) {
        self.0.insert(0, (place, edit));
    }

    /// Keep an edit for a place, behind those that are there.
    pub fn add(&mut self, place: Place, edit: Edit) {
        self.0.push((place, edit));
    }

    /// End the one that is in sight in a place.
    pub fn remove(&mut self, place: &Place) {
        if let Some(index) = self.0.iter().position(|(at, _)| at == place) {
            self.0.remove(index);
        }
    }

    /// End the one with this number. Returns where it was.
    pub fn end(&mut self, number: u64) -> Option<Place> {
        let index = self.0.iter().position(|(_, edit)| edit.number == number)?;
        Some(self.0.remove(index).0)
    }

    /// Take out all of a place.
    pub fn take(&mut self, place: &Place) -> Vec<Edit> {
        let taken = self.0.extract_if(.., |(at, _)| at == place);
        taken.map(|(_, edit)| edit).collect()
    }
}
