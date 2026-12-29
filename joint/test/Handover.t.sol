// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {CompanyPlans} from "./CompanyPlans.sol";
import {GaleedSuccessionBook} from "./GaleedSuccessionBook.sol";
import {Chelek} from "../src/Chelek.sol";

/// A person who hands their record on in the family's succession book, as the payee of a plan and
/// as its reader: the plan stays with the address that was written, on either side.
contract HandoverTest is CompanyPlans {
    GaleedSuccessionBook internal book = GaleedSuccessionBook(0x3dB7c505dd25361F1A66f6c5Bd96b48df27f668c);

    function setUp() public {
        vm.etch(address(book), address(new GaleedSuccessionBook()).code);
        setUpPlans();
    }

    function changeKey(address from, address to) internal {
        vm.prank(from);
        book.declare(to);
        vm.prank(to);
        book.accede(from);
    }

    /// The payee's former wallet takes, and ends; the new one does neither.
    function test_a_payee_who_changes_key() public {
        address w = address(0xA07);
        address w2 = address(0xA072);
        bytes32 id = plan(w);
        changeKey(w, w2);
        later();
        takesNothing(w2, id);
        endsNothing(w2, id, w);
        takes(w, id, w);
        vm.prank(w);
        m.cancelAll(w);
        assertTrue(ended(id));
        bytes32 next = plan(w2);
        later();
        takesNothing(w, next);
        takes(w2, next, w2);
    }

    /// The reader's former wallet goes on paying and is the one that ends it.
    function test_a_reader_who_changes_key() public {
        address r2 = address(0x4EAD2);
        c.mint(r2, 1e9);
        bytes32 id = plan(led);
        changeKey(reader, r2);
        later();
        uint256 had = c.balanceOf(reader);
        takes(C, id, led);
        assertEq(had - c.balanceOf(reader), 5e6);
        assertEq(c.balanceOf(r2), 1e9);
        endsNothing(r2, id, led);
        vm.prank(reader);
        m.cancel(one(id));
        assertTrue(ended(id));
    }

    /// A company cannot end by a former key's hand, and a proposal posted before the poster
    /// handed the record on is executed all the same.
    function test_an_end_posted_by_a_key_that_is_then_former() public {
        address A2 = address(0xA11CE2);
        bytes32 id = plan(led);
        uint256 p = post(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (led))));
        changeKey(A, A2);
        vm.prank(A);
        vm.expectRevert(Chelek.NotCurrent.selector);
        co.object(p);
        warpPast(co, p);
        co.executeProposal(p);
        assertTrue(ended(id));
    }
}
