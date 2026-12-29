use planora_kernel::{Arena, Id, catch_foreign};
use std::collections::HashSet;

#[test]
fn arena_push_index_and_iter() {
    let mut a: Arena<&str> = Arena::new();
    assert!(a.is_empty());
    let x = a.push("x");
    let y = a.push("y");
    assert_eq!(a.len(), 2);
    assert_eq!(a[x], "x");
    assert_eq!(a[y], "y");
    let all: Vec<_> = a.iter().map(|(id, v)| (id.index(), *v)).collect();
    assert_eq!(all, vec![(0, "x"), (1, "y")]);
}

#[test]
fn arena_index_mut() {
    let mut a: Arena<i32> = Arena::new();
    let id = a.push(1);
    a[id] = 5;
    assert_eq!(a[id], 5);
}

#[test]
fn ids_are_copy_eq_hash_ord() {
    let a: Id<String> = Id::from_index(3);
    let b = a;
    assert_eq!(a, b);
    assert!(Id::<String>::from_index(1) < Id::<String>::from_index(2));
    let mut set = HashSet::new();
    set.insert(a);
    assert!(set.contains(&b));
}

fn arena(items: &[&'static str]) -> (Arena<&'static str>, Vec<Id<&'static str>>) {
    let mut a = Arena::new();
    let ids = items.iter().map(|s| a.push(*s)).collect();
    (a, ids)
}

/// Punkt 18: Eine Kennung aus Körper A trifft in Körper B kein Element, statt still das mit
/// derselben Nummer.
#[test]
fn foreign_id_is_not_found() {
    let (a, ids) = arena(&["a0", "a1"]);
    let (mut b, _) = arena(&["b0", "b1", "b2"]);
    assert_eq!(a.get(ids[1]), Some(&"a1"));
    assert_eq!(b.get(ids[1]), None);
    assert!(!b.contains(ids[1]));
    let read = catch_foreign(|| b[ids[1]]);
    assert!(read.is_err(), "{read:?}");
    let written = catch_foreign(|| b[ids[1]] = "x");
    assert!(written.is_err());
    assert_eq!(b[b.id_at(1).unwrap()], "b1");
}

/// Die ausdrückliche Umrechnung zwischen gleich nummerierten Körpern.
#[test]
fn counterpart_is_the_same_number_here() {
    let (_, ids) = arena(&["a0", "a1", "a2"]);
    let (b, _) = arena(&["b0", "b1"]);
    assert_eq!(b[b.counterpart(ids[1])], "b1");
    assert_eq!(
        b.get(b.counterpart(ids[2])),
        None,
        "keine solche Nummer hier"
    );
    assert_eq!(b.id_at(2), None);
}

/// Eine Kopie kennt alle bisherigen Kennungen; was beide danach anhängen, ist verschieden.
#[test]
fn copies_share_only_what_they_had() {
    let (mut a, ids) = arena(&["0", "1"]);
    let mut b = a.clone();
    assert_eq!(b[ids[1]], "1");
    let in_a = a.push("neu in a");
    let in_b = b.push("neu in b");
    assert_eq!(in_a, in_b, "gleiche Nummer");
    assert_eq!((a.get(in_b), b.get(in_a)), (None, None));
    assert_eq!((a[in_a], b[in_b]), ("neu in a", "neu in b"));
    let c = b.clone();
    assert_eq!((c[ids[0]], c[in_b], c.get(in_a)), ("0", "neu in b", None));
    let all: Vec<_> = c.iter().map(|(id, v)| c[id] == *v).collect();
    assert_eq!(all, [true; 3]);
}

/// Nach dem Kürzen gilt eine alte Kennung auch dann nicht, wenn ihre Nummer neu vergeben ist.
#[test]
fn truncated_ids_stay_invalid() {
    let (mut a, ids) = arena(&["0", "1", "2"]);
    a.truncate(1);
    let new = a.push("neu");
    assert_eq!(new.index(), 1);
    assert_eq!((a.get(ids[0]), a.get(ids[1])), (Some(&"0"), None));
    assert_eq!(a[new], "neu");
}

/// Der Stempel zählt nicht bei Vergleich, Hash, Ordnung und Ausgabe.
#[test]
fn stamp_is_invisible() {
    let (a, x) = arena(&["0", "1"]);
    let (b, y) = arena(&["0", "1"]);
    assert_eq!(x, y);
    assert!(x[0] < y[1]);
    assert!(x.iter().copied().collect::<HashSet<_>>().contains(&y[1]));
    assert_eq!(format!("{x:?}{a:?}"), format!("{y:?}{b:?}"));
    assert_eq!(std::mem::size_of::<Id<String>>(), 8);
}

/// Nummern aus Dateien tragen keinen Stempel, ebenso die Kennungen eines Speichers ohne Stempel.
#[test]
fn unstamped_ids_are_checked_by_range_only() {
    let (a, _) = arena(&["0", "1"]);
    assert_eq!(a.get(Id::from_index(1)), Some(&"1"));
    assert_eq!(a.get(Id::from_index(2)), None);
    let mut s: Arena<&str> = Arena::unstamped();
    let id = s.push("s");
    let mut other = Arena::unstamped();
    other.push("anderer Stand");
    assert_eq!(other[id], "anderer Stand");
}

/// Nur der Abbruch wegen einer fremden Kennung wird zum Fehler; andere Paniken laufen weiter.
#[test]
fn catch_foreign_lets_other_panics_through() {
    assert_eq!(catch_foreign(|| 7), Ok(7));
    let other = std::panic::catch_unwind(|| catch_foreign(|| -> () { panic!("anderer Fehler") }));
    assert!(other.is_err());
}
