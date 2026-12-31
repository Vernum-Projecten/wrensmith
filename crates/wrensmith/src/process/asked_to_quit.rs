// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Who asks the app to quit from outside. macOS sends the same Apple event for Quit in the Dock and for the end of
//! a session, and only the second one carries a reason:
//! <https://developer.apple.com/documentation/coreservices/kaequitreason>

use objc2_core_services::{AEEventID, AEKeyword, kAEQuitApplication, kAEQuitReason};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager};

/// Says whether a person asks for it. Call it while GPUI tells about the end. Without an event nobody knows, so
/// this says no.
pub(super) fn by_a_person() -> bool {
    let event = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent();
    event.is_some_and(|event| comes_from_a_person(&event))
}

fn comes_from_a_person(event: &NSAppleEventDescriptor) -> bool {
    const REASON: AEKeyword = kAEQuitReason;
    const QUIT: AEEventID = kAEQuitApplication;
    let has_reason = event.attributeDescriptorForKeyword(REASON).is_some()
        || event.paramDescriptorForKeyword(REASON).is_some();
    event.eventID() == QUIT && !has_reason
}

#[cfg(test)]
mod tests {
    use objc2_core_services::{
        kAEQuitAll, kAEReallyLogOut, kAERestart, kAEShutDown, kAnyTransactionID,
        kAutoGenerateReturnID, kCoreEventClass,
    };

    use super::*;

    fn event(id: AEEventID) -> objc2::rc::Retained<NSAppleEventDescriptor> {
        NSAppleEventDescriptor::appleEventWithEventClass_eventID_targetDescriptor_returnID_transactionID(
            kCoreEventClass,
            id,
            None,
            kAutoGenerateReturnID.try_into().unwrap(),
            kAnyTransactionID.try_into().unwrap(),
        )
    }

    #[test]
    fn a_reason_means_the_end_of_a_session() {
        assert!(comes_from_a_person(&event(kAEQuitApplication)));
        assert!(!comes_from_a_person(&event(kAEQuitReason)), "another event");
        for reason in [kAEQuitAll, kAEShutDown, kAERestart, kAEReallyLogOut] {
            let reason = NSAppleEventDescriptor::descriptorWithEnumCode(reason);
            let attribute = event(kAEQuitApplication);
            attribute.setAttributeDescriptor_forKeyword(&reason, kAEQuitReason);
            assert!(!comes_from_a_person(&attribute));
            let parameter = event(kAEQuitApplication);
            parameter.setParamDescriptor_forKeyword(&reason, kAEQuitReason);
            assert!(!comes_from_a_person(&parameter));
        }
    }
}
