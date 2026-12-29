// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test, Vm} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatCoin} from "./support/FiatCoin.sol";

/// A coin that answers a payment in some other way, and may come back in first.
contract OddCoin {
    uint256 public kind; Monthly m; bytes[] back; uint256 public entered; uint256 public passed;
    function be(uint256 k) external { kind = k; }
    function aim(Monthly m_, bytes calldata d) external { m = m_; back.push(d); }
    function go(bytes calldata d) external returns (bool ok) { (ok,) = address(m).call(d); }
    function transferFrom(address, address, uint256) external returns (bool) {
        uint256 k = kind;
        if (k == 1) return false; if (k == 2) assembly { return(0, 0) } if (k == 3) assembly { mstore(0, 1) return(0, 64) } if (k == 4) assembly { mstore(0, 2) return(0, 32) } if (k == 5) revert("no");
        if (k == 6 && entered == 0) { entered = 1; for (uint256 i; i < back.length; i++) { (bool ok,) = address(m).call(back[i]); if (ok) passed |= 1 << i; } }
        return true;
    }
}

contract MonthlyCoinTest is Test {
    FiatLogic c; Monthly m; address to = address(0xB0B); uint256 constant T0 = 1798434000; bytes32[] ids; address[] rs;
    function setUp() public {
        vm.warp(T0); c = FiatLogic(address(new FiatCoin(address(new FiatLogic())))); m = new Monthly(IERC20(address(c)));
        for (uint256 i; i < 6; i++) { address r = address(uint160(0x5000 + i)); rs.push(r); c.mint(r, 1e9); vm.prank(r); c.approve(address(m), 1e9); vm.prank(r); ids.push(m.open(0, to, uint96(1e6 * (i + 1)), 12)); }
        vm.warp(T0 + 30 days);
    }
    function lastOf(bytes32 id) internal view returns (uint24 l, uint40 at) { (,,, l,, at,) = m.plans(id); }
    function one(bytes32 x) internal pure returns (bytes32[] memory l) { l = new bytes32[](1); l[0] = x; }

    /// Any mix of wallets: the good ones are taken, the others are marked and stay as they were.
    function testFuzz_a_wallet_stops_only_itself(uint8[6] calldata how) public {
        uint256 sum; uint256 had = c.balanceOf(to);
        for (uint256 i; i < 6; i++) { uint256 k = how[i] % 6; if (k == 1) c.burn(rs[i], c.balanceOf(rs[i])); if (k == 2) { vm.prank(rs[i]); c.approve(address(m), 1e6 * (i + 1) - 1); } if (k == 3) c.list(rs[i], true); if (k == 4) { vm.prank(rs[i]); m.cancel(one(ids[i])); } if (k == 5) c.burn(rs[i], c.balanceOf(rs[i]) - 1e6 * (i + 1)); if (k == 0 || k == 5) sum += 1e6 * (i + 1); }
        vm.prank(to); assertEq(m.charge(ids), sum); assertEq(c.balanceOf(to) - had, sum);
        for (uint256 i; i < 6; i++) { uint256 k = how[i] % 6; (uint24 l, uint40 at) = lastOf(ids[i]); if (k == 0 || k == 5) { assertEq(l, 2027 * 12); assertEq(at, T0 + 30 days); } else { assertEq(l, 2026 * 12 + 11); assertEq(at, T0); } }
    }
    /// While the coin is paused, or refuses the payee or this contract, nobody is taken and nothing is lost.
    function test_a_stopped_coin_costs_nobody_a_month() public {
        for (uint256 k; k < 3; k++) { uint256 s = vm.snapshotState(); if (k == 0) c.pause(true); else c.list(k == 1 ? to : address(m), true); vm.prank(to); assertEq(m.charge(ids), 0); vm.expectRevert(); vm.prank(rs[0]); m.open(bytes32(uint256(1)), to, 1, 1); (address p,,,,,,) = m.plans(m.idOf(rs[0], bytes32(uint256(1)))); assertEq(p, address(0)); c.pause(false); c.list(k == 1 ? to : address(m), false); vm.prank(to); assertEq(m.charge(ids), 21e6); vm.revertToState(s); }
    }
    /// With this coin a visit on too little gas is undone as a whole: no reader who can pay is marked.
    function test_too_little_gas_marks_nobody() public {
        bytes memory d = abi.encodeCall(m.charge, (ids)); uint256 ok; uint256 undone; vm.recordLogs();
        for (uint256 g = 24_000; g < 500_000; g += 499) { uint256 s = vm.snapshotState(); vm.cool(address(m)); vm.cool(address(c)); vm.prank(to); (bool y, bytes memory out) = address(m).call{gas: g}(d); if (y) { ok++; assertEq(abi.decode(out, (uint256)), 21e6); } else undone++; Vm.Log[] memory l = vm.getRecordedLogs(); for (uint256 i; i < l.length; i++) if (y) assertTrue(l[i].topics[0] != Monthly.Missed.selector, "marked"); vm.revertToState(s); }
        assertGt(ok, 100); assertGt(undone, 100);
    }
    /// One plan, every single amount of gas around the edge.
    function test_too_little_gas_marks_not_even_one() public {
        bytes memory d = abi.encodeCall(m.charge, (one(ids[0])));
        for (uint256 g = 10_000; g < 90_000; g += 7) { uint256 s = vm.snapshotState(); vm.cool(address(m)); vm.cool(address(c)); vm.prank(to); (bool y, bytes memory out) = address(m).call{gas: g}(d); if (y) assertEq(abi.decode(out, (uint256)), 1e6); vm.revertToState(s); }
    }
    /// The same while the payee's wallet stands empty, when a payment costs the most.
    function test_too_little_gas_marks_nobody_when_the_payee_is_empty() public {
        c.burn(to, c.balanceOf(to)); bytes memory d = abi.encodeCall(m.charge, (one(ids[0])));
        for (uint256 g = 40_000; g < 120_000; g += 7) { uint256 s = vm.snapshotState(); vm.cool(address(m)); vm.cool(address(c)); vm.prank(to); (bool y, bytes memory out) = address(m).call{gas: g}(d); if (y) assertEq(abi.decode(out, (uint256)), 1e6, vm.toString(g)); vm.revertToState(s); }
    }
    /// A permission of any making, handed in by anyone first or not, never opens on other terms.
    function testFuzz_the_permission_is_only_a_permission(uint256 value, uint256 deadline, uint8 how) public {
        address r = vm.addr(0xA11CE); c.mint(r, 1e9); bytes memory d;
        { (uint8 v, bytes32 a, bytes32 b) = vm.sign(0xA11CE, c.digest(r, address(m), value, deadline)); if (how % 3 == 1) try c.permit(r, address(m), value, deadline, v, a, b) {} catch {} if (how % 3 == 2) v ^= 1; d = abi.encodeCall(m.openWithPermit, (0, to, 5e6, 3, value, deadline, v, a, b)); }
        bool good = how % 3 != 2 && deadline >= block.timestamp && value >= 5e6; vm.prank(r); (bool ok,) = address(m).call(d); assertEq(ok, good); assertEq(c.balanceOf(r), good ? 1e9 - 5e6 : 1e9); (address p,,,,,,) = m.plans(m.idOf(r, 0)); assertEq(p, good ? r : address(0));
    }

    // ---- coins that are not this one

    function odd() internal returns (OddCoin o, Monthly n, bytes32 id) { o = new OddCoin(); n = new Monthly(IERC20(address(o))); vm.prank(rs[0]); id = n.open(0, address(o), 5e6, 12); vm.warp(vm.getBlockTimestamp() + 31 days); }
    /// Whatever it answers short of true, a month is not used up.
    function test_a_payment_not_answered_with_true_uses_up_no_month() public {
        (OddCoin o, Monthly n, bytes32 id) = odd(); bytes memory d = abi.encodeCall(n.charge, (one(id))); o.aim(n, d);
        for (uint256 k = 1; k < 6; k++) { if (k == 3) continue; o.be(k); o.go(d); (,,, uint24 l,,,) = n.plans(id); assertEq(l, 2027 * 12, vm.toString(k)); o.be(5); vm.prank(rs[0]); vm.expectRevert(); n.open(bytes32(k), address(o), 1, 1); }
        o.be(0); vm.prank(address(o)); assertEq(n.charge(one(id)), 5e6);
    }
    /// Coming back in while a month is taken: not again, and a stranger's name stays refused.
    function test_coming_back_in_while_a_month_is_taken() public {
        (OddCoin o, Monthly n, bytes32 id) = odd(); vm.prank(rs[1]); bytes32 theirs = n.open(0, to, 1, 12); vm.warp(vm.getBlockTimestamp() + 31 days);
        o.aim(n, abi.encodeCall(n.charge, (one(id)))); o.aim(n, abi.encodeCall(n.charge, (one(theirs)))); o.aim(n, abi.encodeCall(n.cancel, (one(theirs)))); o.aim(n, abi.encodeCall(n.cancelAll, (to))); o.be(6);
        bytes32[] memory l = new bytes32[](2); l[0] = l[1] = id; vm.prank(address(o)); assertEq(n.charge(l), 5e6); assertEq(o.passed(), 1); (,,, uint24 last,,,) = n.plans(theirs); assertEq(last, 2027 * 12 + 1);
    }
}
