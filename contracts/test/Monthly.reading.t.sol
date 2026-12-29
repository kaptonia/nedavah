// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test, Vm} from "forge-std/Test.sol";
import {VmSafe} from "forge-std/Vm.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {Reading} from "./support/Reading.sol";

/// Answers every question with words it was given: so many bytes, the first word as told, or refuses.
contract Teller {
    struct Say { bool set; bool refuses; uint16 long; uint256 first; }
    mapping(bytes32 => Say) says;
    function tell(bytes4 what, uint256 of_, bool refuses, uint16 long, uint256 first) external { says[keccak256(abi.encode(what, of_))] = Say(true, refuses, long, first); }
    fallback() external {
        uint256 a = msg.data.length < 36 ? 0 : uint256(bytes32(msg.data[4:36]));
        Say memory s = says[keccak256(abi.encode(msg.sig, a))];
        if (!s.set) return;
        bytes memory r = new bytes(uint256(s.long) + 32);
        for (uint256 i = 64; i <= r.length; i += 32) assembly { mstore(add(r, i), 1) }
        (uint256 first, uint256 long, bool refuses) = (s.first, s.long, s.refuses);
        assembly { mstore(add(r, 32), first) if refuses { revert(add(r, 32), long) } return(add(r, 32), long) }
    }
}

/// The compiled code against what was read out of its instructions: the same calldata from the same
/// state, and then the same answer byte for byte, the same calls out, the same logs, the same words.
contract MonthlyReadingTest is Test {
    Teller coin;
    Teller[4] tellers;
    address m;
    bytes code;
    bytes read;
    address[9] who;
    bytes32[] ids;
    uint256 seed;

    bytes32 fresh;
    uint256 taken;
    uint256 missed;
    address lastPaid;

    struct Seen { bool ok; bytes32 answer; bytes32 calls; bytes32 logs; uint256[] slots; uint256[] words; }

    function setUp() public {
        vm.warp(1798434000);
        coin = new Teller();
        for (uint256 i; i < 4; i++) tellers[i] = new Teller();
        m = address(new Monthly(IERC20(address(coin))));
        code = m.code;
        read = address(new Reading(address(coin))).code;
        who = [address(0xA1), address(0xA2), address(0xB1), address(tellers[0]), address(tellers[1]), address(tellers[2]), address(tellers[3]), m, address(0xC1)];
        for (uint256 i; i < 9; i++) {
            coin.tell(bytes4(0x23b872dd), uint160(who[i]), false, 32, 1);
        }
        ids.push(keccak256("no plan"));
        // the first teller is a ledger, the second its company, with one who holds and one who manages
        tellers[0].tell(bytes4(0x6904c94d), 0, false, 32, uint160(address(tellers[1])));
        tellers[1].tell(bytes4(0xc3d073ff), uint160(who[8]), false, 32, 1);
        tellers[1].tell(bytes4(0x7f41826b), uint160(who[1]), false, 160, 1);
    }

    /// Mostly somebody who may, for the plan or the payee in question.
    function fit(address to) internal returns (address) {
        uint256 k = next(8);
        if (k == 0 || to == address(0)) return who[next(9)];
        if (to != who[3] || k == 1) return to;
        return [who[8], who[1], who[4]][next(3)];
    }

    function next(uint256 n) internal returns (uint256) { seed = uint256(keccak256(abi.encode(seed))); return seed % n; }

    function run(bytes memory how, address from, bytes memory d, uint256 value) internal returns (Seen memory s) {
        vm.etch(m, how);
        vm.deal(from, value);
        vm.recordLogs();
        vm.startStateDiffRecording();
        vm.prank(from);
        bytes memory r;
        (s.ok, r) = m.call{value: value, gas: 25e6}(d);
        VmSafe.AccountAccess[] memory a = vm.stopAndReturnStateDiff();
        Vm.Log[] memory l = vm.getRecordedLogs();
        s.answer = keccak256(r);
        (taken, missed) = (0, 0);
        for (uint256 i; i < l.length; i++) {
            if (l[i].topics[0] == Monthly.Charged.selector) { taken++; (,, lastPaid,,,,) = Monthly(m).plans(l[i].topics[1]); }
            if (l[i].topics[0] == Monthly.Missed.selector) missed++;
        }
        for (uint256 i; i < l.length; i++) s.logs = keccak256(abi.encode(s.logs, l[i].emitter, l[i].topics, l[i].data));
        uint256 n;
        for (uint256 i; i < a.length; i++) n += a[i].storageAccesses.length;
        uint256[] memory k = new uint256[](n);
        n = 0;
        for (uint256 i; i < a.length; i++) {
            if (a[i].accessor == m && (a[i].kind == VmSafe.AccountAccessKind.Call || a[i].kind == VmSafe.AccountAccessKind.StaticCall)) s.calls = keccak256(abi.encode(s.calls, a[i].kind, a[i].account, a[i].value, a[i].data));
            for (uint256 j; j < a[i].storageAccesses.length; j++) if (a[i].storageAccesses[j].account == m && a[i].storageAccesses[j].isWrite) k[n++] = uint256(a[i].storageAccesses[j].slot);
        }
        s.slots = new uint256[](n);
        s.words = new uint256[](n);
        for (uint256 i; i < n; i++) { s.slots[i] = k[i]; s.words[i] = uint256(vm.load(m, bytes32(k[i]))); }
    }

    function both(address from, bytes memory d, uint256 value) internal returns (bool) {
        uint256 at = vm.snapshotState();
        Seen memory b = run(read, from, d, value);
        vm.revertToState(at);
        Seen memory a = run(code, from, d, value);
        assertEq(a.ok, b.ok, "went through");
        assertEq(a.answer, b.answer, "answer");
        assertEq(a.calls, b.calls, "calls out");
        assertEq(a.logs, b.logs, "logs");
        for (uint256 i; i < b.slots.length; i++) assertEq(uint256(vm.load(m, bytes32(b.slots[i]))), b.words[i], "a word");
        for (uint256 i; i < a.slots.length; i++) {
            bool found;
            for (uint256 j; j < b.slots.length; j++) if (a.slots[i] == b.slots[j]) found = true;
            assertTrue(found, "a word only one of them writes");
        }
        return a.ok;
    }

    function some(uint256 same) internal returns (bytes32[] memory l) {
        l = new bytes32[](next(5));
        bool alike = next(2) == 0;
        for (uint256 i; i < l.length; i++) l[i] = ids[alike ? same : next(ids.length)];
    }

    /// Now and then a call is bent: a word replaced, the end cut off, or something added.
    function bent(bytes memory d) internal returns (bytes memory) {
        uint256 k = next(16);
        if (k == 0 && d.length >= 36) {
            uint256 i = 4 + 32 * next((d.length - 4) / 32);
            uint256[6] memory v = [uint256(0), type(uint256).max, uint256(1) << 160 | 1, 32 * next(6), 1 << 64, 1 << 255];
            uint256 w = v[next(6)];
            assembly { mstore(add(add(d, 32), i), w) }
        }
        if (k == 1) { uint256 n = next(d.length + 1); assembly { mstore(d, n) } }
        if (k == 2) d = bytes.concat(d, bytes32(next(type(uint256).max)));
        return d;
    }

    function change() internal {
        uint256 k = next(8);
        if (k < 2 || k > 5) vm.warp(block.timestamp + next(35 days));
        if (k == 2) {
            uint256 kind = next(10);
            coin.tell(bytes4(0x23b872dd), uint160(who[next(3) == 0 ? next(9) : next(2)]), kind == 1, kind == 2 ? 31 : kind == 3 ? 64 : 32, kind == 4 ? 0 : kind == 5 ? 2 : 1);
        }
        if (k == 3) tellers[next(4)].tell(bytes4(0x6904c94d), 0, next(8) == 0, uint16([31, 32, 32, 32, 33, 32][next(6)]), uint160(who[next(9)]) | (next(8) == 0 ? 1 << 160 : 0));
        if (k == 4) tellers[next(4)].tell(bytes4(0xc3d073ff), uint160(who[next(9)]), next(8) == 0, uint16([31, 32, 32, 64][next(4)]), next(3));
        if (k == 5) tellers[next(4)].tell(bytes4(0x7f41826b), uint160(who[next(9)]), next(8) == 0, uint16([96, 127, 128, 160][next(4)]), next(3));
    }

    function call_() internal returns (address from, bytes memory d, uint256 kind) {
        from = who[next(9)];
        kind = next(16);
        kind = kind < 5 ? kind % 2 : kind < 12 ? 2 : kind == 12 ? 5 : kind == 13 ? 6 : 7;
        if (kind > 4 && kind < 7 && next(2) == 0) kind = 2;
        address to = who[next(2) == 0 ? 2 + next(2) : next(9)];
        uint256 same = ids.length == 1 ? 0 : next(20) == 0 ? 0 : 1 + next(ids.length - 1);
        (,, address its,,,,) = Monthly(m).plans(ids[same]);
        if (kind < 2) {
            from = who[next(2) == 0 ? next(2) : next(9)];
            uint256 salt = next(16);
            uint256 amount = next(8) == 0 ? next(2) * type(uint96).max : 1 + next(1e9);
            uint256 months = next(4) == 0 ? next(14) : 12;
            fresh = keccak256(abi.encode(from, salt));
            if (kind == 0) return (from, abi.encodeWithSelector(0xf8fe4493, salt, to, amount, months), 0);
            coin.tell(bytes4(0xd505accf), uint160(from), next(2) == 0, uint16(next(65)), 1);
            return (from, bytes.concat(abi.encodeWithSelector(0x2bc175ab, salt, to, amount, months), abi.encode(next(1e9), next(1e9), next(256), next(1e9), next(1e9))), 1);
        }
        if (kind < 5) return (fit(its), abi.encodeWithSelector(0xd66062ee, some(same)), 2);
        if (kind == 5) return (next(2) == 0 ? from : fit(its), abi.encodeWithSelector(0xbdccc3f4, some(same)), 3);
        if (kind == 6) return (fit(to), abi.encodeWithSelector(0x97e8f717, to), 4);
        uint32[6] memory v = [uint32(0x60b127eb), 0x7f819629, 0xaa4f2653, 0x92c6979e, 0xfc0c546a, 0xfda068cf];
        uint256 q = next(7);
        if (q == 6) return (from, abi.encodeWithSelector(0xc5104d25, to, next(1e9)), 5);
        return (from, abi.encodeWithSelector(bytes4(v[q]), q == 0 ? uint160(to) : q == 1 ? next(type(uint256).max) : uint256(ids[next(ids.length)])), 5);
    }

    function testFuzz_the_code_does_what_its_instructions_say(uint256 s) public {
        walk(s);
    }

    /// Forty calls from a state with four plans: two paid to a wallet, two to a company's ledger.
    function walk(uint256 s) public returns (uint256[9] memory done) {
        seed = s;
        for (uint256 i; i < 4; i++) {
            address from = who[i % 2];
            assertTrue(both(from, abi.encodeWithSelector(0xf8fe4493, 100 + i, who[2 + i / 2], 1e6 + i, 12), 0));
            ids.push(keccak256(abi.encode(from, 100 + i)));
        }
        for (uint256 i; i < 40; i++) {
            change();
            (address from, bytes memory d, uint256 kind) = call_();
            if (!both(from, bent(d), next(40) == 0 ? 1 : 0)) continue;
            done[kind]++;
            if (kind < 2 && ids[ids.length - 1] != fresh) ids.push(fresh);
            if (kind == 2) { done[6] += taken; done[7] += missed; if (from != lastPaid) done[8] += taken; }
        }
    }

    /// The walks above reach every entry with success, months taken by the payee and by a company's
    /// people, and months marked as missed.
    function test_the_walks_reach_every_entry() public {
        uint256[9] memory sum;
        uint256 at = vm.snapshotState();
        for (uint256 i; i < 30; i++) {
            uint256[9] memory one = this.walk(i);
            vm.revertToState(at);
            for (uint256 j; j < 9; j++) sum[j] += one[j];
        }
        string[9] memory n = ["opened", "opened with a permission", "came", "ended", "ended all", "asked", "taken", "missed", "taken for a company"];
        for (uint256 i; i < 9; i++) { emit log_named_uint(n[i], sum[i]); assertGt(sum[i], 0, n[i]); }
    }

    /// A month is due 21 days after the last payment to the second, and not a second before.
    function test_the_second_a_month_is_due() public {
        uint256 at = block.timestamp;
        assertTrue(both(who[0], abi.encodeWithSelector(0xf8fe4493, 0, who[2], 1, 12), 0));
        bytes32[] memory l = new bytes32[](1);
        l[0] = keccak256(abi.encode(who[0], 0));
        vm.warp(at + 21 days - 1);
        assertTrue(both(who[2], abi.encodeWithSelector(0xd66062ee, l), 0));
        assertEq(taken, 0);
        vm.warp(at + 21 days);
        assertTrue(both(who[2], abi.encodeWithSelector(0xd66062ee, l), 0));
        assertEq(taken, 1);
    }

    /// The last round, the ends of the calendar's three bytes, and entries that are none.
    function test_the_edges_are_the_same() public {
        address a = who[2];
        vm.store(m, keccak256(abi.encode(a, uint256(1))), bytes32(uint256(254)));
        assertTrue(both(a, abi.encodeWithSelector(0x97e8f717, a), 0));
        assertFalse(both(a, abi.encodeWithSelector(0x97e8f717, a), 0));
        // the month before the last three bytes can write, and the last
        uint256 z = (uint256(type(uint24).max) - 2) / 12 * 31556952 - 719468 days;
        uint256 opened;
        for (uint256 i; i < 30; i++) {
            vm.warp(z + i * 15 days);
            if (both(who[0], abi.encodeWithSelector(0xf8fe4493, i, a, 1, 1 + i % 12), 0)) opened++;
        }
        assertTrue(opened > 0 && opened < 30, "both sides of the end of the calendar");
        for (uint256 i; i < 64; i++) both(a, abi.encodePacked(bytes4(keccak256(abi.encode(i))), uint256(uint160(a))), 0);
    }
}
