// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatProxy} from "./FiatLike.sol";

/// Calls put together by hand: lists that lie at odd places, that overlap their own head, that say
/// they are longer than they are. A call is read as the list it names or refused, and nothing in
/// between; and what a list holds never makes up for who calls.
contract MonthlyCalldataTest is Test {
    FiatLogic c;
    Monthly m;
    address reader = address(0x4EAD);
    address to = address(0xB0B);
    address stranger = address(0xBAD);
    uint256 constant T0 = 1798434000; // 2026-12-28
    bytes32[3] ids;

    function setUp() public {
        vm.warp(T0);
        c = FiatLogic(address(new FiatProxy()));
        m = new Monthly(IERC20(address(c)));
        c.mint(reader, 1e12);
        vm.startPrank(reader);
        c.approve(address(m), 1e12);
        for (uint256 i; i < 3; i++) ids[i] = m.open(bytes32(i), to, uint96(10 ** i), 12);
        vm.stopPrank();
        vm.warp(T0 + 28 days);
    }

    function call(address who, bytes memory d) internal returns (bool ok, bytes memory r) {
        vm.prank(who);
        (ok, r) = address(m).call(d);
    }

    function state() internal view returns (bytes32) {
        bytes memory all;
        for (uint256 i; i < 3; i++) {
            uint256 s = uint256(keccak256(abi.encode(ids[i], uint256(0))));
            all = abi.encodePacked(all, vm.load(address(m), bytes32(s)), vm.load(address(m), bytes32(s + 1)));
        }
        return keccak256(abi.encodePacked(all, m.rounds(to), c.balanceOf(reader), c.balanceOf(to)));
    }

    /// The list is found where the head says, aligned or not, with anything before and behind it.
    function testFuzz_a_list_is_read_where_it_lies(uint8 before, uint8 behind) public {
        bytes memory d = abi.encodePacked(
            m.charge.selector, uint256(32) + before, new bytes(before), uint256(2), ids[2], ids[0], new bytes(behind)
        );
        (bool ok, bytes memory r) = call(to, d);
        assertTrue(ok);
        assertEq(abi.decode(r, (uint256)), 101);
    }

    /// A head that points at itself: a list of none, or a list whose length is the head.
    function test_a_head_that_is_its_own_list() public {
        bytes32 s = state();
        (bool ok, bytes memory r) = call(stranger, abi.encodePacked(m.charge.selector, uint256(0)));
        assertTrue(ok);
        assertEq(abi.decode(r, (uint256)), 0);
        // the head 1 names a length that begins one byte in: 1 << 8 | the byte behind it
        (ok,) = call(to, abi.encodePacked(m.charge.selector, uint256(1), ids[0]));
        assertFalse(ok);
        assertEq(state(), s);
    }

    /// Lengths and offsets past the end, and those that would come round to the beginning.
    function test_a_list_longer_than_the_call_is_refused() public {
        bytes32 s = state();
        uint256[6] memory at = [uint256(32), 32, 32, 33, type(uint256).max - 31, 1 << 64];
        uint256[6] memory n = [uint256(2), 1 << 251, type(uint256).max, 1, 1, 1];
        bytes4[2] memory e = [m.charge.selector, m.cancel.selector];
        for (uint256 i; i < 6; i++) {
            for (uint256 k; k < 2; k++) {
                (bool ok,) = call(to, abi.encodePacked(e[k], at[i], n[i], ids[0]));
                assertFalse(ok);
            }
        }
        assertEq(state(), s);
    }

    /// Whatever bytes a stranger sends to whichever entry, with the names of plans among them,
    /// no plan, no round and no wallet of others changes.
    function testFuzz_a_strangers_bytes_change_nothing(uint8 entry, uint8 at, uint8 n, uint8 which, bytes calldata rest, bool raw) public {
        bytes4[5] memory e = [m.charge.selector, m.cancel.selector, m.cancelAll.selector, m.open.selector, m.openWithPermit.selector];
        bytes memory d = raw
            ? abi.encodePacked(e[entry % 5], rest)
            : abi.encodePacked(e[entry % 5], uint256(at), uint256(n % 5), ids[which % 3], uint256(uint160(to)), ids[(which % 3 + 1) % 3], rest);
        bytes32 s = state();
        call(stranger, d);
        assertEq(state(), s);
    }

    /// Any order and any repetition of three plans takes each once.
    function testFuzz_order_and_repetition(uint8[24] calldata pick, uint8 n) public {
        bytes32[] memory l = new bytes32[](n % 25);
        bool[3] memory in_;
        for (uint256 i; i < l.length; i++) {
            l[i] = ids[pick[i] % 3];
            in_[pick[i] % 3] = true;
        }
        uint256 sum;
        for (uint256 i; i < 3; i++) if (in_[i]) sum += 10 ** i;
        uint256 had = c.balanceOf(to);
        vm.prank(to);
        assertEq(m.charge(l), sum);
        assertEq(c.balanceOf(to) - had, sum);
        vm.prank(to);
        assertEq(m.charge(l), 0);
    }

    /// A name that is nobody's plan stops a list wherever it stands, for the payee and the reader.
    function testFuzz_an_unknown_name_stops_a_list(bytes32 x, uint8 at) public {
        vm.assume(x != ids[0] && x != ids[1] && x != ids[2]);
        bytes32[] memory l = new bytes32[](4);
        uint256 k;
        for (uint256 i; i < 4; i++) l[i] = i == at % 4 ? x : ids[k++];
        bytes32 s = state();
        (bool ok,) = call(to, abi.encodeCall(m.charge, (l)));
        assertFalse(ok);
        (ok,) = call(to, abi.encodeCall(m.cancel, (l)));
        assertFalse(ok);
        (ok,) = call(reader, abi.encodeCall(m.cancel, (l)));
        assertFalse(ok);
        assertEq(state(), s);
    }

    /// Two readers, or two numbers, never share a name: it is the hash of two whole words.
    function testFuzz_a_name_is_of_one_reader_and_one_number(address a, bytes32 x, address b, bytes32 y) public view {
        assertEq(m.idOf(a, x), keccak256(bytes.concat(bytes32(uint256(uint160(a))), x)));
        if (a != b || x != y) assertTrue(m.idOf(a, x) != m.idOf(b, y));
        assertTrue(m.idOf(a, x) != m.idOf(a, bytes32(uint256(x) ^ 1)));
        assertTrue(m.idOf(a, x) != m.idOf(a, bytes32(uint256(x) ^ (1 << 255))));
    }

    /// The least and the most of each term.
    function test_the_ends_of_the_terms() public {
        c.mint(reader, uint256(type(uint96).max) * 2);
        vm.startPrank(reader);
        c.approve(address(m), type(uint256).max);
        bytes32 big = m.open(bytes32(uint256(8)), address(0xCAFE), type(uint96).max, 12);
        bytes32 small = m.open(bytes32(uint256(9)), address(0xCAFE), 1, 1);
        vm.stopPrank();
        vm.warp(T0 + 60 days);
        bytes32[] memory l = new bytes32[](2);
        (l[0], l[1]) = (big, small);
        vm.prank(address(0xCAFE));
        assertEq(m.charge(l), type(uint96).max);
        assertEq(c.balanceOf(address(0xCAFE)), uint256(type(uint96).max) * 2 + 1);
    }

    /// A list of a thousand, and what one more on it costs.
    function test_a_long_list() public {
        vm.startPrank(reader);
        bytes32[] memory l = new bytes32[](1000);
        for (uint256 i; i < 1000; i++) l[i] = m.open(bytes32(100 + i), to, 1, 12);
        vm.stopPrank();
        vm.warp(T0 + 60 days);
        vm.prank(to);
        assertEq(m.charge(l), 1000);
        vm.prank(reader);
        m.cancel(l);
        vm.warp(T0 + 90 days);
        vm.prank(to);
        assertEq(m.charge(l), 0);
    }
}
