// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";

/// A coin that comes back into Monthly while it is asked to pay, as a reader and as a payee of its
/// own, and then pays, says no or reverts. It counts what it was asked to move.
contract Turning {
    Monthly public m; bytes[] calls; uint256 public ending; bool busy; uint256 public worked; mapping(address => mapping(address => uint256)) public moved;
    function set(Monthly m_) external { m = m_; }
    function plan(bytes[] calldata c_, uint256 e) external { delete calls; for (uint256 i; i < c_.length; i++) calls.push(c_[i]); ending = e; worked = 0; }
    function run(bytes calldata d) external returns (bool ok, bytes memory r) { return address(m).call(d); }
    function permit(address, address, uint256, uint256, uint8, bytes32, bytes32) external { _in(); }
    function transferFrom(address f, address t, uint256 v) external returns (bool) { _in(); if (ending == 1) return false; require(ending != 2); moved[f][t] += v; return true; }
    function _in() private { if (busy) return; busy = true; for (uint256 i; i < calls.length; i++) { (bool ok,) = address(m).call(calls[i]); if (ok) worked |= 1 << i; } busy = false; }
}
contract MonthlyReentryTest is Test {
    Turning c; Monthly m; address reader = address(0x4EAD); uint256 constant T0 = 1798434000; bytes32 id; bytes32 id2;
    function setUp() public { vm.warp(T0); c = new Turning(); m = new Monthly(IERC20(address(c))); c.set(m); vm.prank(reader); id = m.open(bytes32(uint256(1)), address(c), 5, 3); vm.prank(reader); id2 = m.open(bytes32(uint256(2)), address(c), 7, 3); }
    function one(bytes32 x) internal pure returns (bytes32[] memory l) { l = new bytes32[](1); l[0] = x; }
    function all() internal view returns (bytes[] memory b) {
        b = new bytes[](5); bytes32[] memory l = new bytes32[](2); l[0] = id; l[1] = id2; b[0] = abi.encodeCall(m.charge, (l)); b[1] = abi.encodeCall(m.open, (bytes32(uint256(9)), reader, 3, 2)); b[2] = abi.encodeCall(m.openWithPermit, (bytes32(uint256(10)), reader, 3, 2, 0, 0, 0, 0, 0)); b[3] = abi.encodeCall(m.cancel, (one(id))); b[4] = abi.encodeCall(m.cancelAll, (address(c)));
    }
    function sums() internal view returns (uint256) { return c.moved(reader, address(c)); }
    /// Taken again from inside its own payment, a month is still paid once, and the other plan once.
    function test_a_month_is_taken_once_from_inside() public {
        vm.warp(T0 + 28 days); c.plan(all(), 0); uint256 had = sums(); (bool ok, bytes memory r) = c.run(abi.encodeCall(m.charge, (one(id)))); assertTrue(ok); assertEq(abi.decode(r, (uint256)), 5); assertEq(c.worked(), 31); assertEq(sums() - had, 12);
        /* what was ended inside stays ended */ c.plan(new bytes[](0), 0); vm.warp(T0 + 58 days); bytes32[] memory l = new bytes32[](2); l[0] = id; l[1] = id2; (ok, r) = c.run(abi.encodeCall(m.charge, (l))); assertEq(abi.decode(r, (uint256)), 0); assertEq(sums() - had, 12);
    }
    /// Refused after all that, the plan is as before, but what was ended inside stays ended.
    function test_a_refused_payment_does_not_bring_back_what_was_ended() public {
        vm.warp(T0 + 28 days); bytes[] memory b = new bytes[](1); b[0] = abi.encodeCall(m.cancel, (one(id))); c.plan(b, 1); (bool ok, bytes memory r) = c.run(abi.encodeCall(m.charge, (one(id)))); assertTrue(ok); assertEq(abi.decode(r, (uint256)), 0); (,,, uint24 last, uint24 end,,) = m.plans(id); assertEq(end, 0); assertEq(last, 2026 * 12 + 11);
        c.plan(new bytes[](0), 0); (ok, r) = c.run(abi.encodeCall(m.charge, (one(id)))); assertEq(abi.decode(r, (uint256)), 0);
    }
    /// Ended by its payee from inside the first payment, a plan is paid for that month and no other.
    function test_ended_while_it_opens() public {
        bytes[] memory b = new bytes[](1); b[0] = abi.encodeCall(m.cancelAll, (address(c))); c.plan(b, 0); vm.prank(reader); bytes32 x = m.open(bytes32(uint256(3)), address(c), 11, 3); uint256 had = sums(); assertEq(had, 23); vm.warp(T0 + 28 days); (, bytes memory r) = c.run(abi.encodeCall(m.charge, (one(x)))); assertEq(abi.decode(r, (uint256)), 0);
    }
    /// A first payment refused after its coin came back in leaves nothing of the plan or of what was done inside.
    function test_nothing_is_left_of_an_opening_from_inside() public {
        for (uint256 e = 1; e < 3; e++) { c.plan(all(), e); vm.prank(reader); vm.expectRevert(); m.open(bytes32(uint256(4)), address(c), 11, 3); (address p,,,,,,) = m.plans(m.idOf(reader, bytes32(uint256(4)))); assertEq(p, address(0)); assertEq(m.rounds(address(c)), 0); (,,,, uint24 end,,) = m.plans(id); assertGt(end, 0); }
    }
}
