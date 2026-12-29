// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatProxy} from "./FiatLike.sol";

contract Firm {
    mapping(address => bool) public holds; mapping(address => bool) public managed; Till public till = new Till();
    function put(address a, bool h, bool b) external { holds[a] = h; managed[a] = b; }
    function managerOf(address a) external view returns (bool, uint32, string[] memory) { return (managed[a], 1, new string[](0)); }
}
contract Till { address public immutable company = msg.sender; }

/// Any list of plans, named by anybody: it goes through only if every one of them is the caller's
/// to take or to end, and then does to each what it does to that one alone.
contract MonthlyBatchTest is Test {
    FiatLogic c; Monthly m; Firm[2] f; bytes32[] ids; address[] payees; address[] callers;
    uint256 constant T0 = 1798434000;
    function setUp() public {
        vm.warp(T0); c = FiatLogic(address(new FiatProxy())); m = new Monthly(IERC20(address(c)));
        for (uint256 i; i < 2; i++) f[i] = new Firm();
        payees = [address(0xB0B), address(0xCAFE), address(f[0].till()), address(f[1].till())];
        // a holder of the first, a manager of the second, one of both, one of none
        callers = [address(0xB0B), address(0xCAFE), address(0x51), address(0x52), address(0x53), address(0x54), address(f[0]), address(f[1]), address(0xA0), address(0xA1), address(0xA2)];
        f[0].put(address(0x51), true, false); f[1].put(address(0x52), false, true); f[0].put(address(0x53), false, true); f[1].put(address(0x53), true, false);
        for (uint256 r; r < 3; r++) { address a = address(uint160(0xA0 + r)); c.mint(a, 1000e6); vm.prank(a); c.approve(address(m), 1000e6); for (uint256 p; p < 4; p++) { vm.prank(a); ids.push(m.open(bytes32(p), payees[p], uint96((r + 1) * 1e6), 12)); } }
    }
    function mayCome(address who, address to) internal view returns (bool) { if (who == to) return true; for (uint256 i; i < 2; i++) if (to == address(f[i].till())) return f[i].holds(who) || f[i].managed(who); return false; }
    function mayEnd(address who, address to) internal view returns (bool) { if (who == to) return true; for (uint256 i; i < 2; i++) if (to == address(f[i].till())) return who == address(f[i]); return false; }
    /// A number above the plans is a name nobody has opened; a zero name is one too.
    function pick(uint256[] memory n) internal view returns (bytes32[] memory l) { l = new bytes32[](n.length); for (uint256 i; i < l.length; i++) { uint256 k = n[i] % 40; l[i] = k < 36 ? ids[k % 12] : k == 36 ? bytes32(0) : keccak256(abi.encode(k)); } }

    function testFuzz_a_list_is_taken_whole_or_not_at_all(uint256 w, uint256[8] calldata pickd, uint256 n, bool narrow, uint256 poor) public {
        address who = callers[w % callers.length]; uint256[] memory s = new uint256[](bound(n, 0, 8)); for (uint256 i; i < s.length; i++) s[i] = narrow ? (pickd[i] % 3) * 4 + (w / 97) % 4 : pickd[i]; bytes32[] memory l = pick(s);
        address broke = address(uint160(0xA0 + poor % 5)); vm.prank(broke); c.approve(address(m), 0); vm.warp(T0 + 28 days);
        bool all = true; uint256 want; uint256[4] memory due; bool[12] memory once;
        for (uint256 i; i < l.length; i++) { (address p, uint96 a, address to,,,,) = m.plans(l[i]); if (p == address(0) || !mayCome(who, to)) { all = false; break; } uint256 k; while (ids[k] != l[i]) k++; if (once[k] || p == broke) continue; once[k] = true; want += a; due[k % 4] += a; }
        uint256[4] memory had; for (uint256 i; i < 4; i++) had[i] = c.balanceOf(payees[i]);
        vm.prank(who); (bool ok, bytes memory r) = address(m).call(abi.encodeCall(m.charge, (l))); assertEq(ok, all); if (ok) assertEq(abi.decode(r, (uint256)), want); else assertEq(bytes4(r), Monthly.NotAllowed.selector);
        for (uint256 i; i < 4; i++) assertEq(c.balanceOf(payees[i]), had[i] + (all ? due[i] : 0)); for (uint256 k; k < 12; k++) { (,,, uint24 last,,,) = m.plans(ids[k]); assertEq(last, 2026 * 12 + 11 + (all && once[k] ? 1 : 0)); }
    }
    function testFuzz_a_list_is_ended_whole_or_not_at_all(uint256 w, uint256[8] calldata pickd, uint256 n, uint256 narrow) public {
        address who = callers[w % callers.length]; uint256[] memory s = new uint256[](bound(n, 0, 8)); for (uint256 i; i < s.length; i++) s[i] = narrow % 3 == 0 ? pickd[i] : narrow % 3 == 1 ? (pickd[i] % 3) * 4 + (w / 97) % 4 : (pickd[i] % 4) + 4 * ((w / 97) % 3); bytes32[] memory l = pick(s);
        bool all = true; bool[12] memory gone; for (uint256 i; i < l.length; i++) { (address p,, address to,,,,) = m.plans(l[i]); if (p == address(0) || (who != p && !mayEnd(who, to))) { all = false; break; } uint256 k; while (ids[k] != l[i]) k++; gone[k] = true; }
        vm.prank(who); (bool ok, bytes memory r) = address(m).call(abi.encodeCall(m.cancel, (l))); assertEq(ok, all); if (!ok) assertEq(bytes4(r), Monthly.NotAllowed.selector);
        for (uint256 k; k < 12; k++) { (,,,, uint24 e,,) = m.plans(ids[k]); assertEq(e, all && gone[k] ? 0 : 2026 * 12 + 22); }
    }
    /// Only the payee itself or its company ends a round, and the others' rounds stand.
    function testFuzz_a_round_is_ended_by_its_own(uint256 w, uint256 p) public {
        address who = callers[w % callers.length]; p %= 4; bool may = mayEnd(who, payees[p]); vm.prank(who); (bool ok,) = address(m).call(abi.encodeCall(m.cancelAll, (payees[p]))); assertEq(ok, may); for (uint256 i; i < 4; i++) assertEq(m.rounds(payees[i]), i == p && may ? 1 : 0);
        vm.warp(T0 + 28 days); for (uint256 k; k < 12; k++) { bytes32[] memory l = new bytes32[](1); l[0] = ids[k]; vm.prank(payees[k % 4]); assertEq(m.charge(l) == 0, may && k % 4 == p); }
    }
}
