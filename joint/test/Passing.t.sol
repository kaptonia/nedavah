// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {CompanyPlans} from "./CompanyPlans.sol";
import {IMonthly, RealCoin} from "./Real.t.sol";
import {Chelek} from "../src/Chelek.sol";

/// A holder of seats that is a contract: takes, and passes a seat on, within one transaction.
contract Hand {
    function take(IMonthly m, bytes32[] calldata l) external returns (uint256) { return m.charge(l); }

    function takePassTake(IMonthly m, Chelek co, Hand to, bytes32[] calldata x, bytes32[] calldata y) external returns (uint256 a, bool again, uint256 b) {
        a = m.charge(x);
        co.transferSeats(address(to), co.seatsOf(address(this)));
        try m.charge(y) { again = true; } catch {}
        b = to.take(m, y);
    }

    /// Called by the company in an act of its own.
    function duringAnAct(IMonthly m, Chelek co, bytes32[] calldata l) external {
        (bool ok,) = address(co).call(abi.encodeCall(co.transferSeats, (address(1), 1)));
        require(!ok, "the company let go of a seat inside an act");
        (ok,) = address(co).call(abi.encodeCall(co.dismiss, (address(this))));
        require(!ok, "the company dismissed inside an act");
        m.charge(l);
    }
}

/// A payee whose word on who comes for it hangs on how much coin it has.
contract Sated {
    RealCoin internal immutable c;
    uint256 internal immutable enough;

    constructor(RealCoin c_, uint256 enough_) { (c, enough) = (c_, enough_); }

    function company() external view returns (address) { return address(this); }
    function holds(address) external view returns (bool) { return c.balanceOf(address(this)) < enough; }
}

/// Who somebody is, from one plan of a list to the next and from one list to the next in a
/// single transaction.
contract PassingTest is CompanyPlans {
    address internal D = address(0xD0D0);

    function setUp() public {
        setUpPlans();
    }

    function list(bytes32 x, bytes32 y, bytes32 z) internal pure returns (bytes32[] memory l) {
        l = new bytes32[](3);
        (l[0], l[1], l[2]) = (x, y, z);
    }

    /// The seat is asked for anew in every list: the hand that passed it on takes no more, in the
    /// same transaction, and the next hand does.
    function test_a_seat_passed_on_between_two_lists() public {
        Hand h = new Hand();
        Hand k = new Hand();
        vm.prank(C);
        co.transferSeats(address(h), 4);
        bytes32 x = plan(led);
        bytes32 y = plan(led);
        later();
        uint256 had = c.balanceOf(led);
        (uint256 a, bool again, uint256 b) = h.takePassTake(m, co, k, one(x), one(y));
        assertEq(a, 5e6);
        assertFalse(again);
        assertEq(b, 5e6);
        assertEq(c.balanceOf(led) - had, 10e6);
        assertEq(c.balanceOf(address(h)) + c.balanceOf(address(k)), 0);
    }

    /// Appointed and taking in one act; while the act runs no seat moves and nobody is dismissed,
    /// so nobody's part changes under a list.
    function test_nobodys_part_changes_while_an_act_runs() public {
        Hand h = new Hand();
        vm.prank(C);
        co.transferSeats(address(h), 1);
        bytes32 id = plan(led);
        later();
        uint256 had = c.balanceOf(led);
        passed(co, A, oneCall(address(h), abi.encodeCall(h.duringAnAct, (m, co, one(id)))));
        assertEq(c.balanceOf(led) - had, 5e6);
        assertEq(co.seatsOf(address(h)), 1);
    }

    /// Payees by turns: each is asked for wherever it differs from the one before, and a holder
    /// of one company takes nothing where the other stands between.
    function test_payees_by_turns() public {
        CharterValues memory u = defaultCharter();
        u.charterHash = keccak256("another table");
        u.seats = 2;
        u.holders = new Chelek.Holder[](2);
        u.holders[0] = Chelek.Holder(C, 1);
        u.holders[1] = Chelek.Holder(D, 1);
        Chelek up = foundCompany(u);
        address upLed = up.ledger();
        bytes32 x = plan(led);
        bytes32 y = plan(upLed);
        bytes32 z = plan(led);
        later();
        address[2] memory half = [A, D]; // one of each table
        for (uint256 i; i < 2; i++) {
            vm.prank(half[i]);
            vm.expectRevert(IMonthly.NotAllowed.selector);
            m.charge(list(x, y, z));
        }
        uint256 a = c.balanceOf(led);
        uint256 b = c.balanceOf(upLed);
        vm.prank(C);
        assertEq(m.charge(list(x, y, z)), 15e6);
        assertEq(c.balanceOf(led) - a, 10e6);
        assertEq(c.balanceOf(upLed) - b, 5e6);
    }

    /// A number no plan has, wherever it stands in the list, undoes the list.
    function test_a_number_of_no_plan_anywhere_in_a_list() public {
        bytes32 x = plan(led);
        bytes32 y = plan(led);
        later();
        bytes32 none = keccak256("no plan");
        bytes32[][3] memory l = [list(none, x, y), list(x, none, y), list(x, y, none)];
        for (uint256 i; i < 3; i++) {
            vm.prank(C);
            vm.expectRevert(IMonthly.NotAllowed.selector);
            m.charge(l[i]);
        }
        vm.prank(C);
        assertEq(m.charge(list(x, y, y)), 10e6);
    }

    /// Asked once for neighbours of one payee. Where a payee's word turns on the very payments of
    /// the list, the rest of that payee's plans in it are taken on the first word: each a month
    /// that was due, and all of it the payee's. The next list is refused.
    function test_a_word_that_turns_on_the_payments_of_the_list() public {
        Sated s = new Sated(c, 20e6);
        bytes32 x = plan(address(s));
        bytes32 y = plan(address(s));
        bytes32 z = plan(address(s));
        later(); // it has 15, and says no from 20
        uint256 t = vm.snapshotState();
        uint256 had = c.balanceOf(reader);
        vm.prank(D);
        assertEq(m.charge(list(x, y, z)), 15e6);
        assertEq(c.balanceOf(address(s)), 30e6);
        assertEq(had - c.balanceOf(reader), 15e6);
        assertEq(c.balanceOf(D), 0);
        later();
        takesNothing(D, x);
        vm.revertToState(t);
        takes(D, x, address(s));
        takesNothing(D, y);
    }
}
