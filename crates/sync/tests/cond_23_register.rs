//! COND-23: the member register travels with the conductor's private
//! library folder, one file per person, so edits on two computers merge per
//! person and a delete reaches the other computer.

mod common;

use common::*;

const ANNA: &str = "Members/00000000000000a1.json";
const BO: &str = "Members/00000000000000b2.json";
const BOARD: &str = "Members/Groups/00000000000000c1.json";

fn read(d: &Device, rel: &str) -> String {
    std::fs::read_to_string(d.lib.join(rel)).unwrap()
}

#[test]
fn cond_23_a_person_edited_on_two_computers_merges_per_person() {
    let shared = temp_dir("shared");
    let a = Device::new(&shared, "A", 1_000);
    let b = Device::new(&shared, "B", 1_000);
    a.add_file(ANNA, br#"{"name":"Anna Ek","part":"S1"}"#);
    a.add_file(BO, br#"{"name":"Bo Strom","part":"B2"}"#);
    a.add_file(BOARD, br#"{"name":"Styrelse","roles":["Ordf"]}"#);
    a.sync();
    b.at(1_100).sync();
    assert_eq!(read(&b, ANNA), r#"{"name":"Anna Ek","part":"S1"}"#);
    // The groups (board, committees) travel too.
    assert_eq!(read(&b, BOARD), r#"{"name":"Styrelse","roles":["Ordf"]}"#);

    // Anna's phone on the Mac, Bo's part on the PC, before either syncs.
    a.at(2_000)
        .add_file(ANNA, br#"{"name":"Anna Ek","part":"S1","phone":"070"}"#);
    b.at(2_100)
        .add_file(BO, br#"{"name":"Bo Strom","part":"B1"}"#);
    a.sync();
    b.sync();
    a.at(3_000).sync();
    for d in [&a, &b] {
        assert!(read(d, ANNA).contains("070"));
        assert!(read(d, BO).contains("B1"));
    }
    assert_eq!(a.hash(), b.hash());

    // Deleted on one computer, gone on the other.
    std::fs::remove_file(b.lib.join(ANNA)).unwrap();
    b.at(4_000).sync();
    a.at(4_100).sync();
    assert!(!a.has_file(ANNA));
    assert!(a.has_file(BO));
}
