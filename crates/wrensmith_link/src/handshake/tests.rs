// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::Cursor;

use proptest::prelude::{any, prop, proptest};

use super::{Abilities, Invitation, InvitationError, Protocols, Token, WhyNot, same_line};
use crate::channel::Address;
use crate::message::{ForgetScene, OpenProject};
use crate::wire::{read_body, write_body};

fn invitation() -> Invitation {
    let mut address = Vec::new();
    write_body(&mut address, &"/somewhere/secret").expect("a text");
    Invitation {
        address: read_body::<Address>(&address).expect("an address"),
        token: Token::random().expect("random numbers"),
    }
}

#[test]
fn the_newest_version_that_both_speak_is_used() {
    let speaks = |oldest, newest| Protocols { oldest, newest };
    let app = speaks(3, 5);
    for (engine, result) in [
        (speaks(3, 5), Ok(5)),
        (speaks(1, 3), Ok(3)),
        (speaks(4, 4), Ok(4)),
        (speaks(5, 9), Ok(5)),
        (speaks(1, 2), Err(WhyNot::EngineTooOld)),
        (speaks(6, 9), Err(WhyNot::EngineTooNew)),
    ] {
        assert_eq!(app.in_common(engine), result, "{engine:?}");
    }
}

#[test]
fn an_engine_fits_every_patch_of_its_bevy() {
    let same = |one: &str, other: &str| {
        same_line(
            &one.parse().expect("a version"),
            &other.parse().expect("a version"),
        )
    };
    assert!(same("0.20.0", "0.20.4"));
    assert!(same("0.21.0-rc.1", "0.21.0-rc.1"));
    assert!(same("0.20.1", "0.20.1+a-build"));
    assert!(!same("0.21.0", "0.21.0-rc.1"));
    assert!(!same("0.21.0-rc.1", "0.21.0-rc.2"));
    assert!(!same("0.21.1-rc.1", "0.21.0-rc.1"));
    assert!(!same("0.20.1", "0.21.0"));
    assert!(!same("1.20.1", "0.20.1"));
}

#[test]
fn the_engine_reads_the_invitation_of_the_app() {
    let given = invitation();
    let mut input = Vec::new();
    given.give(&mut input).expect("a list takes everything");
    let got = Invitation::get(input.as_slice()).expect("an invitation");
    assert!(got.token.is(&given.token));
    assert_eq!(got.address, given.address);
}

#[test]
fn a_person_who_starts_the_engine_hears_that_it_belongs_to_the_app() {
    let typed = Invitation::get(b"help me please\n".as_slice());
    assert!(matches!(typed, Err(InvitationError::NotOurs)));
    let nothing = Invitation::get(b"".as_slice());
    assert!(matches!(nothing, Err(InvitationError::Read(_))));
}

#[test]
fn nothing_shows_the_secret_or_the_address() {
    let invitation = invitation();
    assert_eq!(format!("{invitation:?}"), "Invitation");
    assert_eq!(format!("{:?}", invitation.token), "Token");
    assert_eq!(format!("{:?}", invitation.address), "Address");
}

#[test]
fn a_token_is_only_itself() {
    let token = Token::random().expect("random numbers");
    assert!(token.is(&token.clone()));
    assert!(!token.is(&Token::random().expect("random numbers")));
    let mut bytes = Vec::new();
    write_body(&mut bytes, &token).expect("numbers");
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    if let Some(almost) = read_body::<Token>(&bytes) {
        assert!(!token.is(&almost));
    }
}

#[test]
fn an_engine_says_what_it_cannot_do() {
    let abilities = Abilities::all().without::<ForgetScene>();
    assert!(!abilities.has::<ForgetScene>());
    assert!(abilities.has::<OpenProject>());
}

proptest! {
    #[test]
    fn any_input_is_an_invitation_or_an_error(bytes in prop::collection::vec(any::<u8>(), 0..99)) {
        drop(Invitation::get(Cursor::new(bytes)));
    }
}
