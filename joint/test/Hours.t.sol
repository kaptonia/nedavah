// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {CompanyPlans} from "./CompanyPlans.sol";
import {Chelek} from "../src/Chelek.sol";
import {GaleedSuccessionBook} from "./GaleedSuccessionBook.sol";

/// How much the hour somebody comes at can cost a company of the standard.
contract HoursTest is CompanyPlans {
    GaleedSuccessionBook internal book = GaleedSuccessionBook(0x3dB7c505dd25361F1A66f6c5Bd96b48df27f668c);
    address internal boss = address(0xB055);
    address internal boss2 = address(0xB0552);

    function setUp() public {
        vm.etch(address(book), address(new GaleedSuccessionBook()).code);
        setUpPlans();
    }

    /// A manager's former key comes in the last second of every month it can. The next month is
    /// then due on the 22nd and not on the 1st; the holders still take each of the twelve.
    function test_a_former_key_that_comes_late_costs_no_month() public {
        appoint(boss);
        vm.prank(boss);
        book.declare(boss2);
        vm.prank(boss2);
        book.accede(boss);
        vm.warp(1830297600); // 2028-01-01
        bytes32 id = plan(led);
        uint32[12] memory next = [1832976000, 1835481600, 1838160000, 1840752000, 1843430400, 1846022400, 1848700800, 1851379200, 1853971200, 1856649600, 1859241600, 1861920000];
        uint256 had = c.balanceOf(led);
        for (uint256 i; i < 11; i++) {
            // at the 22nd it is due however late the month before was taken
            vm.warp(uint256(next[i]) + 21 days);
            uint256 s = vm.snapshotState();
            takes(C, id, led);
            vm.revertToState(s);
            vm.warp(uint256(next[i + 1]) - 1);
            takes(boss, id, led);
        }
        assertEq(c.balanceOf(led) - had, 55e6);
        assertEq(c.balanceOf(boss), 0);
        endsNothing(boss, id, led);
    }

    /// One who manages two companies and names both in one list loses the list to a dismissal at
    /// either; two lists stand apart, and the holders of each need nobody.
    function test_a_dismissal_at_one_company_and_the_list_of_two() public {
        CharterValues memory u = defaultCharter();
        u.charterHash = keccak256("the other company");
        Chelek other = foundCompany(u);
        address led2 = other.ledger();
        appoint(boss);
        string[] memory tags = new string[](1);
        tags[0] = "nedavah";
        passed(other, A, oneCall(address(other), abi.encodeCall(other.appoint, (boss, tags))));
        bytes32[] memory l = new bytes32[](2);
        (l[0], l[1]) = (plan(led), plan(led2));
        later();
        vm.prank(C);
        co.dismiss(boss);
        vm.prank(boss);
        vm.expectRevert(IMonthlyErrors.NotAllowed.selector);
        m.charge(l);
        takesNothing(boss, l[0]);
        takes(boss, l[1], led2);
        takes(C, l[0], led);
    }

    /// What comes in after the company named its successor is still its holders' to draw.
    function test_a_month_taken_after_the_successor_is_named_reaches_the_holders() public {
        bytes32 id = plan(led);
        passed(co, A, oneCall(address(co), abi.encodeCall(co.setSuccessor, (address(0x5CC)))));
        later();
        takes(C, id, led);
        address[3] memory h = [A, B, C];
        address[3] memory f = [FA, FB, FC];
        for (uint256 i; i < 3; i++) {
            vm.prank(h[i]);
            co.withdraw(address(c));
            assertEq(c.balanceOf(f[i]), 10e6 * co.seatsOf(h[i]) / co.seatCount());
        }
        assertEq(c.balanceOf(led), 0);
    }
}

interface IMonthlyErrors {
    error NotAllowed();
}
