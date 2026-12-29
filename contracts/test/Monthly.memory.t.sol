// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatCoin} from "./support/FiatCoin.sol";

/// Answers with so many bytes: the first word as told, all other bytes ones.
contract Lengths {
    mapping(bytes4 => uint256) long;
    mapping(bytes4 => uint256) first;
    function say(bytes4 s, uint256 n, uint256 w) external { long[s] = n; first[s] = w; }
    fallback() external {
        (uint256 n, uint256 w) = (long[msg.sig], first[msg.sig]);
        assembly {
            for { let i := 32 } lt(i, n) { i := add(i, 32) } { mstore(i, not(0)) }
            mstore(0, w)
            return(0, n)
        }
    }
}

/// What an answer leaves in memory, and what a later answer can find there.
contract MonthlyMemoryTest is Test {
    FiatLogic c;
    Monthly m;
    Lengths ledger;
    Lengths company;
    address reader = address(0x4EAD);
    address who = address(0xC1);
    uint256 constant T0 = 1798434000;
    bytes4 constant COMPANY = 0x6904c94d;
    bytes4 constant HOLDS = 0xc3d073ff;
    bytes4 constant MANAGER = 0x7f41826b;

    function setUp() public {
        vm.warp(T0);
        c = FiatLogic(address(new FiatCoin(address(new FiatLogic()))));
        m = new Monthly(IERC20(address(c)));
        (ledger, company) = (new Lengths(), new Lengths());
        ledger.say(COMPANY, 32, uint160(address(company)));
        c.mint(reader, 1e15);
        vm.prank(reader);
        c.approve(address(m), type(uint256).max);
    }

    function open(uint256 salt, address to) internal returns (bytes32) { vm.prank(reader); return m.open(bytes32(salt), to, 5e6, 12); }
    function takes(bytes32[] memory l) internal returns (bool ok) { vm.prank(who); (ok,) = address(m).call(abi.encodeCall(m.charge, (l))); }

    /// Every length of answer to each question, with a first word that would admit: `company()` counts
    /// at 32 bytes and at no other, `holds` from 32, `managerOf` from 128.
    function test_the_length_at_which_an_answer_counts() public {
        bytes32[] memory l = new bytes32[](1);
        l[0] = open(0, address(ledger));
        vm.warp(T0 + 28 days);
        for (uint256 q; q < 3; q++) {
            for (uint256 n; n < 200; n++) {
                uint256 s = vm.snapshotState();
                if (q == 0) { ledger.say(COMPANY, n, uint160(address(company))); company.say(HOLDS, 32, 1); }
                if (q == 1) company.say(HOLDS, n, 1);
                if (q == 2) company.say(MANAGER, n, 1);
                assertEq(takes(l), q == 0 ? n == 32 : q == 1 ? n >= 32 : n >= 128);
                vm.revertToState(s);
            }
        }
    }

    /// A company that answers yes leaves nothing for one that answers short: after a long and true
    /// answer, an answer of 0 to 31 bytes from the next company still admits nobody.
    function test_a_short_answer_finds_no_earlier_one() public {
        (Lengths ledger2, Lengths company2) = (new Lengths(), new Lengths());
        ledger2.say(COMPANY, 32, uint160(address(company2)));
        company.say(HOLDS, 4096, 1);
        bytes32[] memory l = new bytes32[](2);
        l[0] = open(0, address(ledger));
        l[1] = open(1, address(ledger2));
        vm.warp(T0 + 28 days);
        for (uint256 n; n < 32; n++) {
            company2.say(HOLDS, n, 1);
            company2.say(MANAGER, n + 96, 1);
            assertFalse(takes(l));
        }
        assertEq(c.balanceOf(address(ledger)), 5e6);
        company2.say(HOLDS, 32, 1);
        assertTrue(takes(l));
    }

    function cost(uint256 n, uint256 from, bool turns, address other) internal returns (uint256 g) {
        bytes32[] memory l = new bytes32[](n);
        for (uint256 i; i < n; i++) l[i] = open(from + i, turns && i % 2 == 1 ? other : address(ledger));
        vm.warp(block.timestamp + 28 days);
        vm.prank(who);
        g = gasleft();
        m.charge(l);
        g -= gasleft();
        vm.warp(T0);
    }

    /// A list costs so much a name however long it is, for one payee and for two that take turns,
    /// each asked again at every turn.
    function test_a_long_list_costs_no_more_a_name() public {
        company.say(HOLDS, 32, 0);
        company.say(MANAGER, 160, 1);
        Lengths ledger2 = new Lengths();
        ledger2.say(COMPANY, 32, uint160(address(company)));
        uint256[4] memory n = [uint256(50), 100, 200, 400];
        for (uint256 k; k < 2; k++) {
            uint256 first;
            for (uint256 i; i < 4; i++) {
                uint256 each = cost(n[i], (k * 4 + i + 1) << 128, k == 1, address(ledger2)) / n[i];
                emit log_named_uint(k == 0 ? "one payee, gas a name" : "two in turns, gas a name", each);
                if (i == 0) first = each;
                assertLt(each, first + first / 10);
            }
        }
    }
}
