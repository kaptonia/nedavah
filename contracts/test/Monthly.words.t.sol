// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test, Vm} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";

contract PlainCoin {
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;
    event Transfer(address indexed from, address indexed to, uint256 value);
    function mint(address a, uint256 v) external { balanceOf[a] += v; }
    function approve(address s, uint256 v) external returns (bool) { allowance[msg.sender][s] = v; return true; }
    function transferFrom(address f, address t, uint256 v) external virtual returns (bool) {
        allowance[f][msg.sender] -= v;
        balanceOf[f] -= v;
        balanceOf[t] += v;
        emit Transfer(f, t, v);
        return true;
    }
}

/// A coin that is its own reader: asked to pay, it first does something at Monthly, then refuses.
contract TurningCoin {
    Monthly m;
    bytes public then_;
    function aim(Monthly m_) external { m = m_; }
    function plan(bytes calldata d) external { then_ = d; }
    function open(address to) external returns (bytes32) { return m.open(0, to, 1, 12); }
    function transferFrom(address, address, uint256) external returns (bool) {
        if (then_.length == 0) return true;
        (bool ok,) = address(m).call(then_);
        require(ok, "then");
        return false;
    }
}

/// What stands in the two words of a plan, what is cut to fit them, and what the calls accept.
contract MonthlyWordsTest is Test {
    PlainCoin c;
    Monthly m;
    address reader = address(0x4EAD);
    address to = address(0xB0B);
    uint256 constant T0 = 1798434000; // 2026-12-28

    function setUp() public {
        vm.warp(T0);
        c = new PlainCoin();
        m = new Monthly(IERC20(address(c)));
        c.mint(reader, type(uint128).max);
        vm.prank(reader);
        c.approve(address(m), type(uint256).max);
    }

    function one(bytes32 id) internal pure returns (bytes32[] memory l) { l = new bytes32[](1); l[0] = id; }
    function word(bytes32 id, uint256 k) internal view returns (uint256) { return uint256(vm.load(address(m), bytes32(uint256(keccak256(abi.encode(id, uint256(0)))) + k))); }

    /// Two words hold a plan, each field whole at its place, and the third is empty.
    function testFuzz_a_plan_is_two_words(uint96 amount, uint8 months, uint8 round, uint160 payee) public {
        amount = uint96(bound(amount, 1, type(uint96).max));
        months = uint8(bound(months, 1, 12));
        address p = address(uint160(bound(payee, 0x10000, type(uint160).max)));
        vm.assume(p != reader && p != address(m));
        vm.store(address(m), keccak256(abi.encode(p, uint256(1))), bytes32(uint256(round)));
        vm.prank(reader);
        bytes32 id = m.open(0, p, amount, months);
        uint256 first = m.monthOf(T0);
        assertEq(word(id, 0), uint256(uint160(reader)) | uint256(amount) << 160);
        assertEq(word(id, 1), uint256(uint160(p)) | first << 160 | (first + months - 1) << 184 | T0 << 208 | uint256(round) << 248);
        assertEq(word(id, 2), 0);
    }

    /// Taking a month changes the month and the time, ending it the last month, and nothing beside.
    function testFuzz_what_each_call_writes(uint96 amount) public {
        amount = uint96(bound(amount, 1, type(uint96).max));
        vm.prank(reader);
        bytes32 id = m.open(0, to, amount, 12);
        (uint256 a, uint256 b) = (word(id, 0), word(id, 1));
        vm.warp(T0 + 28 days);
        vm.prank(to);
        m.charge(one(id));
        uint256 changed = uint256(type(uint24).max) << 160 | uint256(type(uint40).max) << 208;
        assertEq(word(id, 0), a);
        assertEq(word(id, 1) & ~changed, b & ~changed);
        b = word(id, 1);
        vm.prank(reader);
        m.cancel(one(id));
        assertEq(word(id, 0), a);
        assertEq(word(id, 1), b & ~(uint256(type(uint24).max) << 184));
    }

    /// Arguments wider than their types are refused, never cut.
    function test_arguments_too_wide_are_refused() public {
        bytes4 s = m.open.selector;
        uint256 t = uint160(to);
        bytes[3] memory bad = [
            abi.encodeWithSelector(s, 0, t, uint256(1) << 96 | 1, 3),
            abi.encodeWithSelector(s, 0, t, 1, uint256(256 + 3)),
            abi.encodeWithSelector(s, 0, uint256(1) << 160 | t, 1, 3)
        ];
        for (uint256 i; i < 3; i++) {
            vm.prank(reader);
            (bool ok,) = address(m).call(bad[i]);
            assertFalse(ok);
        }
        vm.prank(reader);
        (bool good,) = address(m).call(abi.encodeWithSelector(s, 0, t, 1, 3));
        assertTrue(good);
    }

    /// No ether is taken by any entry, nor by an unknown one.
    function test_no_ether_comes_in() public {
        vm.deal(to, 10 ether);
        bytes[4] memory d = [bytes(""), abi.encodeCall(m.charge, (new bytes32[](0))), abi.encodeCall(m.cancel, (new bytes32[](0))), abi.encodeCall(m.cancelAll, (to))];
        for (uint256 i; i < 4; i++) {
            vm.prank(to);
            (bool ok,) = address(m).call{value: 1}(d[i]);
            assertFalse(ok);
        }
    }

    /// The calendar repeats every 400 years of 146097 days, and holds past the last time a plan can name.
    function testFuzz_the_calendar_repeats_every_400_years(uint40 t, uint16 eras) public view {
        uint256 later = uint256(t) + uint256(eras) * 146097 days;
        vm.assume(later < 44_000_000_000_000);
        assertEq(m.monthOf(later), uint256(m.monthOf(t)) + uint256(eras) * 4800);
    }

    function test_leap_days_of_years_and_centuries() public view {
        assertEq(m.monthOf(951782400), 2000 * 12 + 1); // 2000-02-29 00:00
        assertEq(m.monthOf(951868799), 2000 * 12 + 1); // 2000-02-29 23:59:59
        assertEq(m.monthOf(951868800), 2000 * 12 + 2); // 2000-03-01
        assertEq(m.monthOf(4107542399), 2100 * 12 + 1); // 2100-02-28 23:59:59
        assertEq(m.monthOf(4107542400), 2100 * 12 + 2); // 2100-03-01
        assertEq(m.monthOf(13574649600 - 1), 2400 * 12 + 1); // 2400-02-29 23:59:59
        assertEq(m.monthOf(13574649600), 2400 * 12 + 2); // 2400-03-01
        assertEq(m.monthOf(type(uint40).max), 36812 * 12 + 1);
    }

    /// A plan ended while its payment is being asked for stays ended when that payment fails.
    function test_what_ends_during_a_failed_payment_stays_ended() public {
        TurningCoin t = new TurningCoin();
        Monthly n = new Monthly(IERC20(address(t)));
        t.aim(n);
        bytes32 id = t.open(to);
        t.plan(abi.encodeCall(n.cancel, (one(id))));
        vm.warp(T0 + 28 days);
        vm.prank(to);
        assertEq(n.charge(one(id)), 0);
        (,,,, uint24 end,,) = n.plans(id);
        assertEq(end, 0);
    }

    /// One who opened in the last second of a month and one who paid then are both due on the 22nd.
    function test_the_last_second_of_a_month_is_due_on_the_22nd() public {
        vm.warp(1798761599); // 2026-12-31 23:59:59
        vm.prank(reader);
        bytes32 id = m.open(0, to, 1, 12);
        vm.warp(1800575999); // 2027-01-21 23:59:59
        vm.prank(to);
        assertEq(m.charge(one(id)), 1);
        vm.warp(1801439999); // 2027-01-31 23:59:59
        vm.prank(to);
        assertEq(m.charge(one(id)), 0);
        vm.warp(1803254400); // 2027-02-22
        vm.prank(to);
        assertEq(m.charge(one(id)), 1);
    }
}
