//! Gruppen der Zeitleiste (Spec Zeitleiste wie Fusion §4.5, §5.3). Bis Task 10 gibt es nur die
//! Kennung: Umordnen in eine Gruppe ([`crate::DropGroup::Into`]) kennt noch keine Gruppe.

/// Kennung einer Zeitleistengruppe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TimelineGroupId(pub u64);
