//! The edits of all places.

use super::edit::Edit;
use crate::panes::chat::place::Place;

/// The edits of all places. The composer shows the first one of a place, and
/// the next one when that is finished. A place can have several if topics were
/// merged.
#[derive(Default)]
pub struct Edits(Vec<(Place, Edit)>);

impl Edits {
    /// The places that have an edit.
    pub fn places(&self) -> impl Iterator<Item = &Place> {
        self.0.iter().map(|(place, _)| place)
    }

    /// The edit that the composer shows for a place.
    pub fn get(&self, place: &Place) -> Option<&Edit> {
        let mut edits = self.0.iter();
        edits.find(|(at, _)| at == place).map(|(_, edit)| edit)
    }

    /// The edit that the composer shows for a place.
    pub fn get_mut(&mut self, place: &Place) -> Option<&mut Edit> {
        let mut edits = self.0.iter_mut();
        edits.find(|(at, _)| at == place).map(|(_, edit)| edit)
    }

    /// All edits.
    pub fn iter(&self) -> impl Iterator<Item = &(Place, Edit)> {
        self.0.iter()
    }

    /// All edits, mutable.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&Place, &mut Edit)> {
        self.0.iter_mut().map(|(place, edit)| (&*place, edit))
    }

    /// Add an edit to a place and show it first.
    pub fn show(&mut self, place: Place, edit: Edit) {
        self.0.insert(0, (place, edit));
    }

    /// Add an edit to a place, after the others there.
    pub fn add(&mut self, place: Place, edit: Edit) {
        self.0.push((place, edit));
    }

    /// Remove the edit that shows in a place.
    pub fn remove(&mut self, place: &Place) {
        if let Some(index) = self.0.iter().position(|(at, _)| at == place) {
            self.0.remove(index);
        }
    }

    /// Remove the edit with this number. Returns its place.
    pub fn end(&mut self, number: u64) -> Option<Place> {
        let index = self.0.iter().position(|(_, edit)| edit.number == number)?;
        Some(self.0.remove(index).0)
    }

    /// Remove all edits of a place and return them.
    pub fn take(&mut self, place: &Place) -> Vec<Edit> {
        let taken = self.0.extract_if(.., |(at, _)| at == place);
        taken.map(|(_, edit)| edit).collect()
    }
}
