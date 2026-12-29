// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {CompanyPlans} from "./CompanyPlans.sol";
import {GaleedSuccessionBook} from "./GaleedSuccessionBook.sol";
import {Chelek} from "../src/Chelek.sol";

/// A company's people who change key, with the family's succession book standing where the
/// standard reads it: which key takes a month for the company, where the money goes, and that
/// no key of anyone's ends a plan.
contract KeysTest is CompanyPlans {
    GaleedSuccessionBook internal book = GaleedSuccessionBook(0x3dB7c505dd25361F1A66f6c5Bd96b48df27f668c);
    address internal M = address(0xB055);
    address internal M2 = address(0xB0552);
    address internal A2 = address(0xA11CE2);

    function setUp() public {
        vm.etch(address(book), address(new GaleedSuccessionBook()).code);
        setUpPlans();
    }

    function changeKey(address from, address to) internal {
        vm.prank(from);
        book.declare(to);
        vm.prank(to);
        book.accede(from);
        assertEq(book.current(from), to);
    }

    /// The appointment belongs to the record, so every key of it takes, into the ledger alone.
    function test_every_key_of_a_managers_record_takes_into_the_ledger() public {
        bytes32 id = plan(led);
        appoint(M);
        changeKey(M, M2);
        later();
        takes(M, id, led);
        later();
        takes(M2, id, led);
        endsNothing(M, id, led);
        endsNothing(M2, id, led);
        // at the company itself the former key is refused
        vm.prank(M);
        vm.expectRevert(Chelek.NotCurrent.selector);
        co.propose(0, noCalls(), address(0), 0, noIssue(), 0);
    }

    /// Dismissed under either key, both stop; appointed again under either, both come back;
    /// an appointment outside the record leaves its former key out.
    function test_a_dismissal_stops_every_key_of_the_record() public {
        bytes32 id = plan(led);
        appoint(M);
        changeKey(M, M2);
        vm.prank(C);
        co.dismiss(M2);
        later();
        takesNothing(M, id);
        takesNothing(M2, id);
        appoint(M2);
        takes(M, id, led);
        vm.prank(C);
        co.dismiss(M);
        address fresh = address(0xF4E5);
        appoint(fresh);
        later();
        takesNothing(M, id);
        takesNothing(M2, id);
        takes(fresh, id, led);
    }

    /// A named successor that has not taken the record up is nobody yet.
    function test_a_key_only_named_takes_nothing() public {
        bytes32 id = plan(led);
        appoint(M);
        vm.prank(M);
        book.declare(M2);
        later();
        takesNothing(M2, id);
        takes(M, id, led);
    }

    /// Seats stand under the address they were given to: the former key takes until the current
    /// key has gathered them, and from then on the current key does.
    function test_a_holders_former_key_takes_until_the_seats_are_gathered() public {
        bytes32 id = plan(led);
        changeKey(A, A2);
        later();
        takesNothing(A2, id);
        takes(A, id, led);
        endsNothing(A, id, led);
        uint256 n = co.seatsOf(A);
        vm.prank(A2);
        co.transferSeatsFrom(A, A2, n);
        later();
        takesNothing(A, id);
        takes(A2, id, led);
        endsNothing(A2, id, led);
        // what the former key brought in is the seats' as ever
        co.withdrawFor(A, address(c));
        co.withdrawFor(A2, address(c));
        assertEq(c.balanceOf(A), 0);
    }
}
