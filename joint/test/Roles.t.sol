// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {CompanyPlans} from "./CompanyPlans.sol";
import {IMonthly} from "./Real.t.sol";
import {Chelek} from "../src/Chelek.sol";
import {ChelekWallet} from "../src/ChelekWallet.sol";

/// One person in several parts at once: reader and holder, reader and manager, payee here and
/// holder there; and companies that hold seats of one another. Each part gives what it gives
/// alone and no more, and the seats share alike whoever of them is in league with whom.
contract RolesTest is CompanyPlans {
    address internal D = address(0xD0D0);
    address internal author = address(0xA07);
    address internal other = address(0x4EAD2);

    function setUp() public {
        setUpPlans();
        address[4] memory l = [A, C, D, other];
        for (uint256 i; i < 4; i++) {
            c.mint(l[i], 1e9);
            vm.prank(l[i]);
            c.approve(address(m), type(uint256).max);
        }
    }

    function planOf(address who, address to) internal returns (bytes32 id) {
        vm.prank(who);
        id = m.open(keccak256(abi.encode(who, to, vm.getBlockTimestamp())), to, 5e6, 12);
    }

    function list(bytes32 x, bytes32 y, bytes32 z) internal pure returns (bytes32[] memory l) {
        l = new bytes32[](3);
        (l[0], l[1], l[2]) = (x, y, z);
    }

    function companyOf(address who, string memory name) internal returns (Chelek x) {
        CharterValues memory u = defaultCharter();
        u.charterHash = keccak256(bytes(name));
        u.seats = 10;
        u.holders = new Chelek.Holder[](1);
        u.holders[0] = Chelek.Holder(who, 10);
        x = foundCompany(u);
    }

    /// Who reads and has a part in the company takes from their own wallet as from another's, and
    /// ends their own plan and nobody else's.
    function reads(address who) internal {
        bytes32 mine = planOf(who, led);
        bytes32 theirs = planOf(other, led);
        later();
        uint256 had = c.balanceOf(who);
        uint256 kept = c.balanceOf(led);
        vm.startPrank(who);
        assertEq(m.charge(list(mine, theirs, mine)), 10e6);
        assertEq(had - c.balanceOf(who), 5e6);
        assertEq(c.balanceOf(led) - kept, 10e6);
        vm.expectRevert(IMonthly.NotAllowed.selector);
        m.cancel(list(mine, theirs, mine));
        assertFalse(ended(mine));
        vm.expectRevert(IMonthly.NotAllowed.selector);
        m.cancelAll(led);
        m.cancel(one(mine));
        vm.stopPrank();
        assertTrue(ended(mine));
        assertFalse(ended(theirs));
        later();
        vm.prank(who);
        assertEq(m.charge(list(mine, theirs, mine)), 5e6);
    }

    function test_a_reader_who_holds_a_seat() public {
        reads(C);
    }

    function test_a_reader_who_manages() public {
        appoint(D);
        reads(D);
    }

    /// Reader of one, payee of another, holder at the payee of a third: one list takes the two
    /// that are theirs to take, and one list ends the two that are theirs to end. The third part
    /// in the wrong list undoes it.
    function test_three_parts_in_one_list() public {
        bytes32 asReader = planOf(C, author);
        bytes32 asPayee = planOf(other, C);
        bytes32 asHolder = planOf(other, led);
        later();
        uint256 had = c.balanceOf(C);
        uint256 kept = c.balanceOf(led);
        vm.startPrank(C);
        vm.expectRevert(IMonthly.NotAllowed.selector);
        m.charge(list(asPayee, asHolder, asReader));
        assertEq(m.charge(list(asPayee, asHolder, asPayee)), 10e6);
        assertEq(c.balanceOf(C) - had, 5e6);
        assertEq(c.balanceOf(led) - kept, 5e6);
        vm.expectRevert(IMonthly.NotAllowed.selector);
        m.cancel(list(asReader, asPayee, asHolder));
        m.cancel(list(asReader, asPayee, asReader));
        vm.stopPrank();
        assertTrue(ended(asReader));
        assertTrue(ended(asPayee));
        assertFalse(ended(asHolder));
    }

    /// Two companies with a seat at each other: neither's people take at the other in person, and
    /// a company holds no seat of its own.
    function test_companies_that_hold_each_other() public {
        Chelek up = companyOf(D, "another table");
        address upLed = up.ledger();
        vm.prank(A);
        co.transferSeats(address(up), 1);
        vm.prank(D);
        up.transferSeats(address(co), 1);
        bytes32 here = plan(led);
        bytes32 there = plan(upLed);
        later();
        takesNothing(D, here);
        takesNothing(A, there);
        takesNothing(address(up), there);
        takes(address(up), here, led);
        takes(address(co), there, upLed);
        endsNothing(address(up), here, led);
        endsNothing(address(co), there, upLed);
        vm.prank(A);
        vm.expectRevert(Chelek.ZeroAddress.selector);
        co.transferSeats(address(co), 1);
    }

    /// A company of the same charter but for one word is another company: its people are nobody here.
    function test_a_company_of_nearly_the_same_name() public {
        Chelek x = companyOf(D, "a charter ");
        bytes32 id = plan(led);
        later();
        takesNothing(D, id);
        takesNothing(address(x), id);
        endsNothing(address(x), id, led);
    }

    /// The most the larger holders can do: hold back as much as the rules let them, and never
    /// come. The least of them comes alone, brings home what was held back, and has a full share.
    function test_the_least_holder_has_a_share_of_every_month() public {
        bytes32 id = plan(led);
        passed(co, A, oneCall(address(co), abi.encodeCall(co.setRetention, (address(c), 5000, 0, 0))));
        later();
        takes(C, id, led);
        co.book(address(c));
        address w = co.wallet();
        assertEq(c.balanceOf(w), 5e6);
        vm.prank(C);
        ChelekWallet(w).sweep(address(c));
        assertApproxEqAbs(co.attributed(C, address(c)), 2e6, 2); // four seats of twenty, two months
        uint256 p = post(co, A, oneCall(address(m), abi.encodeCall(m.cancelAll, (led))));
        vm.prank(B);
        co.affirm(p);
        vm.prank(C);
        co.object(p);
        warpPast(co, p);
        vm.expectRevert(Chelek.NotPending.selector);
        co.executeProposal(p);
        assertFalse(ended(id));
    }

    /// A holder in league with the reader comes as late as can be, every month: the others can
    /// still take each month, from the 22nd at the latest, and the reader pays all that was agreed.
    function test_a_holder_who_always_comes_last_costs_no_month() public {
        uint256 last = 1798761599; // 2026-12-31 23:59:59 UTC
        vm.warp(last);
        bytes32 id = plan(led);
        uint256 had = c.balanceOf(led);
        for (uint256 i; i < 11; i++) {
            last += daysIn(i) * 1 days;
            uint256 s = vm.snapshotState();
            vm.warp(last + 1 - (daysIn(i) - 21) * 1 days); // the 22nd at midnight
            takes(A, id, led);
            vm.revertToState(s);
            vm.warp(last);
            takes(C, id, led);
        }
        assertEq(c.balanceOf(led) - had, 55e6);
    }

    /// The days of each month of 2027, but for its last.
    function daysIn(uint256 i) internal pure returns (uint256) {
        return [uint256(31), 28, 31, 30, 31, 30, 31, 31, 30, 31, 30][i];
    }
}
