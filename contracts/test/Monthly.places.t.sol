// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatProxy} from "./FiatLike.sol";

/// A ledger and its company in one, for a payee that gets its code late or loses it.
contract LateLedger {
    address immutable boss;
    constructor(address b) { boss = b; }
    function company() external view returns (address) { return address(this); }
    function holds(address who) external view returns (bool) { return who == boss; }
    function managerOf(address) external pure returns (bool, uint32, string[] memory t) { return (false, 0, t); }
}

/// Opens while it is being built, when it has no code yet, and is a reader like any other.
contract OpensAtBirth {
    constructor(FiatLogic c, Monthly m, address to) {
        c.approve(address(m), type(uint256).max);
        m.open(0, to, 5, 12);
    }
    function end(Monthly m, bytes32 id) external { bytes32[] memory l = new bytes32[](1); l[0] = id; m.cancel(l); }
}

/// Where a plan may send its money, and which contracts may be a reader.
contract MonthlyPlacesTest is Test {
    FiatLogic c;
    Monthly m;
    address reader = address(0x4EAD);
    address stranger = address(0xBAD);
    uint256 constant T0 = 1798434000; // 2026-12-28
    uint256 salt;

    function setUp() public {
        vm.warp(T0);
        c = FiatLogic(address(new FiatProxy()));
        m = new Monthly(IERC20(address(c)));
        c.mint(reader, 1e12);
        vm.prank(reader);
        c.approve(address(m), 1e12);
    }

    function start(address to) internal returns (bytes32) { vm.prank(reader); return m.open(bytes32(++salt), to, 5, 12); }
    function one(bytes32 id) internal pure returns (bytes32[] memory l) { l = new bytes32[](1); l[0] = id; }
    function end(bytes32 id) internal view returns (uint24 e) { (,,,, e,,) = m.plans(id); }
    function closed(address who, bytes32 id, address to) internal {
        vm.startPrank(who);
        vm.expectRevert(Monthly.NotAllowed.selector);
        m.charge(one(id));
        vm.expectRevert(Monthly.NotAllowed.selector);
        m.cancel(one(id));
        vm.expectRevert(Monthly.NotAllowed.selector);
        m.cancelAll(to);
        vm.stopPrank();
    }

    /// The built-in contracts, the coin, its logic, a second Monthly: nobody comes for them, and
    /// the reader ends the plan as any other.
    function test_places_nobody_comes_for() public {
        Monthly second = new Monthly(IERC20(address(c)));
        for (uint256 k = 1; k < 21; k++) {
            address to = k < 19 ? address(uint160(k)) : k == 19 ? address(c) : address(second);
            bytes32 id = start(to);
            vm.warp(T0 + 28 days);
            closed(stranger, id, to);
            closed(address(c), start(address(0xCAFE)), address(0xCAFE));
            vm.prank(reader);
            m.cancel(one(id));
            assertEq(end(id), 0);
            vm.warp(T0);
        }
        assertEq(c.balanceOf(address(m)), 0);
    }

    /// The contract's own address is refused through both entries and for every caller, also when
    /// it is written with more bits than an address has.
    function test_no_way_of_writing_the_contracts_own_address() public {
        vm.startPrank(reader);
        vm.expectRevert(Monthly.BadTerms.selector);
        m.open(0, address(m), 5, 12);
        vm.expectRevert(Monthly.BadTerms.selector);
        m.openWithPermit(0, address(m), 5, 12, 5, type(uint256).max, 27, 0, 0);
        for (uint256 b = 160; b < 256; b++) {
            (bool ok,) = address(m).call(abi.encodeWithSelector(m.open.selector, 0, uint256(uint160(address(m))) | 1 << b, 5, 12));
            assertFalse(ok);
        }
        vm.stopPrank();
        assertEq(c.balanceOf(address(m)), 0);
        assertEq(c.balanceOf(reader), 1e12);
    }

    /// An empty address that gets the code of a ledger: from then on its people come for the
    /// months still to be had, none that went by, into that address alone. When the code is gone
    /// again, only the address itself does.
    function test_a_payee_that_gets_its_code_late_and_loses_it() public {
        address boss = address(0xB055);
        bytes memory code = abi.encodePacked(type(LateLedger).creationCode, abi.encode(boss));
        address to = vm.computeCreate2Address(bytes32(uint256(7)), keccak256(code), address(this));
        bytes32 id = start(to);
        vm.warp(T0 + 28 days);
        closed(boss, id, to);
        vm.warp(T0 + 60 days);
        assertEq(address(new LateLedger{salt: bytes32(uint256(7))}(boss)), to);
        closed(stranger, id, to);
        vm.prank(boss);
        assertEq(m.charge(one(id)), 5);
        vm.prank(boss);
        assertEq(m.charge(one(id)), 0);
        assertEq(c.balanceOf(to), 10);
        assertEq(c.balanceOf(boss), 0);
        vm.etch(to, "");
        vm.warp(T0 + 90 days);
        closed(boss, id, to);
        vm.prank(to);
        assertEq(m.charge(one(id)), 5);
    }

    /// A reader with no code yet, and with code later, holds the plan by its address.
    function test_a_reader_that_opens_while_it_is_built() public {
        bytes memory code = abi.encodePacked(type(OpensAtBirth).creationCode, abi.encode(c, m, address(0xB0B)));
        address at = vm.computeCreate2Address(0, keccak256(code), address(this));
        c.mint(at, 100);
        OpensAtBirth r = new OpensAtBirth{salt: 0}(c, m, address(0xB0B));
        assertEq(address(r), at);
        bytes32 id = m.idOf(at, 0);
        assertEq(c.balanceOf(address(0xB0B)), 5);
        r.end(m, id);
        assertEq(end(id), 0);
    }

    /// Paying oneself through another address of one's own costs only oneself: the other address
    /// gets what the first agreed to, and has no say over anybody else's plans.
    function test_a_reader_who_pays_themselves_by_another_address() public {
        address mine = address(0x317E);
        bytes32 id = start(mine);
        bytes32 others = start(address(0xB0B));
        vm.warp(T0 + 28 days);
        vm.prank(mine);
        assertEq(m.charge(one(id)), 5);
        closed(mine, others, address(0xB0B));
        assertEq(c.balanceOf(mine) + c.balanceOf(address(0xB0B)) + c.balanceOf(reader), 1e12);
    }

    /// Built for an address that has no code, the contract opens nothing.
    function test_a_coin_that_is_not_there() public {
        Monthly n = new Monthly(IERC20(address(0xDEAD)));
        vm.startPrank(reader);
        vm.expectRevert();
        n.open(0, address(0xB0B), 5, 12);
        vm.expectRevert();
        n.openWithPermit(0, address(0xB0B), 5, 12, 5, 5, 27, 0, 0);
        vm.stopPrank();
        (address p,,,,,,) = n.plans(n.idOf(reader, 0));
        assertEq(p, address(0));
    }

    /// The last second of a month and the first of the next are two months, and the 21 days are
    /// counted to the second.
    function test_a_second_either_way() public {
        uint256 feb = 1801440000; // 2027-02-01 00:00
        vm.warp(feb - 1);
        bytes32 id = start(address(0xB0B));
        vm.warp(feb);
        vm.prank(address(0xB0B));
        assertEq(m.charge(one(id)), 0);
        vm.warp(feb - 1 + 21 days - 1);
        vm.prank(address(0xB0B));
        assertEq(m.charge(one(id)), 0);
        vm.warp(feb - 1 + 21 days);
        vm.prank(address(0xB0B));
        assertEq(m.charge(one(id)), 5);
        vm.warp(feb + 28 days); // 2027-03-01, the month after
        vm.prank(address(0xB0B));
        assertEq(m.charge(one(id)), 0);
    }

    /// At the last time a plan can hold, plans still open, are paid once and end.
    function test_the_last_time_a_plan_can_hold() public {
        vm.warp(type(uint40).max);
        bytes32 id = start(address(0xB0B));
        (,,, uint24 last, uint24 e, uint40 at,) = m.plans(id);
        assertEq(at, type(uint40).max);
        assertEq(e, last + 11);
        vm.prank(address(0xB0B));
        assertEq(m.charge(one(id)), 0);
        vm.prank(reader);
        m.cancel(one(id));
        assertEq(end(id), 0);
    }
}
