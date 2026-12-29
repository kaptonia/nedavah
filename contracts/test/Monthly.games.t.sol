// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test, Vm} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";

/// A coin that refuses as USDC does: paused, or with the caller, the payer or the payee on its list.
contract ListCoin {
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;
    mapping(address => bool) public listed;
    bool public paused;
    uint256 public weight;
    function weigh(uint256 g) external { weight = g; }
    function pause(bool on) external { paused = on; }
    function list(address a, bool on) external { listed[a] = on; }
    function mint(address a, uint256 v) external { balanceOf[a] += v; }
    function approve(address s, uint256 v) external returns (bool) { allowance[msg.sender][s] = v; return true; }
    function transfer(address t, uint256 v) external returns (bool) { balanceOf[msg.sender] -= v; balanceOf[t] += v; return true; }
    function transferFrom(address f, address t, uint256 v) external returns (bool) {
        require(!paused, "paused");
        uint256 g = gasleft(); uint256 w = weight; while (g - gasleft() < w) {}
        require(!listed[msg.sender] && !listed[f] && !listed[t], "listed");
        require(v <= balanceOf[f], "balance");
        require(v <= allowance[f][msg.sender], "allowance");
        allowance[f][msg.sender] -= v; balanceOf[f] -= v; balanceOf[t] += v; return true;
    }
}

/// The parties of a plan against one another: at the turn of a month, in the same block, with one
/// allowance for several payees, and with strangers and the coin in the way.
contract GamesTest is Test {
    ListCoin c; Monthly m;
    address reader = address(0x4EAD); address to = address(0xB0B); address other = address(0xCAFE); address stranger = address(0xBAD);
    uint256 salt;

    function setUp() public { vm.warp(civil(2027, 1, 10)); c = new ListCoin(); m = new Monthly(IERC20(address(c))); ready(reader); }
    function ready(address a) internal { c.mint(a, 1e15); vm.prank(a); c.approve(address(m), type(uint256).max); }
    function plan(address who, address payee, uint96 v, uint8 n) internal returns (bytes32) { vm.prank(who); return m.open(bytes32(++salt), payee, v, n); }
    function plan() internal returns (bytes32) { return plan(reader, to, 5e6, 12); }
    function one(bytes32 id) internal pure returns (bytes32[] memory l) { l = new bytes32[](1); l[0] = id; }
    function take(bytes32 id) internal returns (uint256) { vm.prank(to); return m.charge(one(id)); }
    function stateOf(bytes32 id) internal view returns (bytes32) { (address a, uint96 b, address d, uint24 e, uint24 f, uint40 g, uint8 h) = m.plans(id); return keccak256(abi.encode(a, b, d, e, f, g, h)); }
    function civil(uint256 y, uint256 mo, uint256 d) internal pure returns (uint256) { unchecked { uint256 yy = mo <= 2 ? y - 1 : y; uint256 yoe = yy % 400; uint256 doy = (153 * (mo > 2 ? mo - 3 : mo + 9) + 2) / 5 + d - 1; return (yy / 400 * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468) * 1 days; } }
    function next(uint256 y, uint256 mo) internal pure returns (uint256, uint256) { return mo == 12 ? (y + 1, 1) : (y, mo + 1); }

    // ---- the turn of a month

    /// Opened, or last taken, in the last second of a month, in each month of a leap year and of
    /// a common one: nothing in the next second, and everything from the 22nd at midnight.
    function test_the_last_second_of_every_month() public {
        for (uint256 y = 2027; y <= 2028; y++) for (uint256 mo = 1; mo <= 12; mo++) {
            (uint256 y1, uint256 m1) = next(y, mo); (uint256 y2, uint256 m2) = next(y1, m1);
            uint256 turn = civil(y1, m1, 1);
            vm.warp(turn - 1); bytes32 id = plan();
            vm.warp(turn); assertEq(take(id), 0);
            vm.warp(turn - 1 + 21 days - 1); assertEq(take(id), 0);
            vm.warp(civil(y1, m1, 22)); assertEq(take(id), 5e6);
            bytes32 b = plan();
            vm.warp(civil(y2, m2, 1) - 1); assertEq(take(b), 0); assertEq(take(id), 0);
            vm.warp(civil(y2, m2, 22)); assertEq(take(b), 5e6); assertEq(take(id), 5e6);
        }
    }
    /// Whenever in a month the last payment was, the opening one or a later one, the next month's can be taken from its 22nd on.
    function testFuzz_from_the_22nd_everything_is_due(uint16 months, uint32 opened, uint32 taken) public {
        uint256 k = bound(months, 0, 2400); uint256 y = 2026 + k / 12; uint256 mo = k % 12 + 1; (uint256 y1, uint256 m1) = next(y, mo); (uint256 y2, uint256 m2) = next(y1, m1);
        uint256 a = civil(y, mo, 1); uint256 b = civil(y1, m1, 1); uint256 d = civil(y2, m2, 1);
        vm.warp(bound(opened, a, b - 1)); bytes32 id = plan();
        vm.warp(bound(taken, civil(y1, m1, 22), d - 1)); assertEq(take(id), 5e6);
        vm.warp(civil(y2, m2, 22)); assertEq(take(id), 5e6); assertEq(take(id), 0);
    }
    /// The last month agreed is taken to its last second and not one longer.
    function test_the_last_month_ends_with_the_month() public {
        bytes32 a = plan(reader, to, 5e6, 2); bytes32 b = plan(reader, to, 5e6, 2); uint256 turn = civil(2027, 3, 1);
        vm.warp(turn - 1); assertEq(take(a), 5e6); vm.warp(turn); assertEq(take(b), 0); vm.warp(civil(2027, 3, 22)); assertEq(take(b), 0); assertEq(take(a), 0);
    }

    // ---- the same block

    function test_taking_and_cancelling_in_one_block() public {
        bytes32 a = plan(); bytes32 b = plan(); vm.warp(civil(2027, 2, 22)); uint256 had = c.balanceOf(reader);
        assertEq(take(a), 5e6); vm.startPrank(reader); m.cancel(one(a)); m.cancel(one(b)); vm.stopPrank(); assertEq(take(b), 0);
        assertEq(had - c.balanceOf(reader), 5e6); vm.warp(civil(2027, 3, 22)); assertEq(take(a), 0); assertEq(take(b), 0);
    }
    function test_opening_and_ending_all_in_one_block() public {
        bytes32 a = plan(); vm.prank(to); m.cancelAll(to); bytes32 b = plan(); vm.warp(civil(2027, 2, 22)); assertEq(take(a), 0); assertEq(take(b), 5e6);
    }
    /// After the last round every plan is still ended one by one, by either side, and new ones run.
    function test_past_the_last_round_each_still_ends() public {
        vm.startPrank(to); for (uint256 i; i < 255; i++) m.cancelAll(to); vm.expectRevert(); m.cancelAll(to); vm.stopPrank();
        bytes32 a = plan(); bytes32 b = plan(); bytes32 d = plan(); vm.prank(to); m.cancel(one(a)); vm.prank(reader); m.cancel(one(b));
        vm.warp(civil(2027, 2, 22)); assertEq(take(a), 0); assertEq(take(b), 0); assertEq(take(d), 5e6);
    }

    // ---- one allowance, several payees

    /// What one payee takes out of a short allowance is missing for the other, whose month waits.
    function test_two_payees_out_of_one_allowance() public {
        bytes32 a = plan(); bytes32 b = plan(reader, other, 5e6, 12); vm.prank(reader); c.approve(address(m), 5e6); vm.warp(civil(2027, 2, 22));
        assertEq(take(a), 5e6); bytes32 was = stateOf(b); vm.prank(other); assertEq(m.charge(one(b)), 0); assertEq(stateOf(b), was);
        vm.prank(reader); c.approve(address(m), 5e6); assertEq(take(a), 0); vm.prank(other); assertEq(m.charge(one(b)), 5e6);
    }

    // ---- strangers

    /// Thousands may open plans to a payee: they pay for it, and the payee names whom they come for.
    function test_a_crowd_of_strangers_plans_costs_the_strangers() public {
        bytes32 a = plan(); ready(stranger); for (uint256 i; i < 200; i++) plan(stranger, to, 1, 1); vm.warp(civil(2027, 2, 22));
        vm.prank(to); uint256 g = gasleft(); assertEq(m.charge(one(a)), 5e6); assertLt(g - gasleft(), 120_000); assertEq(c.balanceOf(to), 10e6 + 200);
    }
    /// The same number picked by somebody else first is another name.
    function test_a_number_taken_first_by_a_stranger() public {
        ready(stranger); vm.prank(stranger); bytes32 a = m.open(bytes32(uint256(7)), to, 1, 1); vm.prank(reader); bytes32 b = m.open(bytes32(uint256(7)), to, 5e6, 12); assertTrue(a != b); assertEq(b, m.idOf(reader, bytes32(uint256(7))));
        vm.prank(stranger); vm.expectRevert(Monthly.NotAllowed.selector); m.cancel(one(b));
    }
    /// Coin sent straight to the contract changes nothing for anyone.
    function test_coin_sent_straight_to_the_contract() public {
        bytes32 a = plan(); c.mint(stranger, 9); vm.prank(stranger); c.transfer(address(m), 9); vm.warp(civil(2027, 2, 22)); assertEq(take(a), 5e6); vm.prank(reader); m.cancel(one(a)); assertEq(c.balanceOf(address(m)), 9);
    }
    /// The contract is nobody's payee: such terms are refused, and nothing is paid.
    function test_the_contract_itself_is_refused_as_payee() public {
        vm.prank(reader); vm.expectRevert(Monthly.BadTerms.selector); m.open(bytes32(uint256(77)), address(m), 5e6, 12); assertEq(c.balanceOf(address(m)), 0);
    }

    // ---- the coin in the way

    /// Paused, or with the payee or this contract on its list, the coin refuses a full wallet: the
    /// month is marked, nothing about the plan changes, the reader's end goes through, and once
    /// the coin lets go within the month it is taken.
    function test_a_coin_that_refuses_a_full_wallet() public {
        for (uint256 k; k < 3; k++) {
            vm.warp(civil(2027 + k, 1, 10)); bytes32 a = plan(); bytes32 b = plan(); vm.warp(civil(2027 + k, 2, 22)); block_(k, true); bytes32 was = stateOf(a);
            vm.expectEmit(address(m)); emit Monthly.Missed(a, uint24((2027 + k) * 12 + 1)); assertEq(take(a), 0); assertEq(stateOf(a), was);
            vm.prank(reader); m.cancel(one(b)); block_(k, false); assertEq(take(a), 5e6); assertEq(take(b), 0);
        }
    }
    function block_(uint256 k, bool on) internal { if (k == 0) c.pause(on); else c.list(k == 1 ? to : address(m), on); }
    /// Come for with any amount of gas, a plan is either paid and marked so or exactly as it was,
    /// whether the coin asks little gas of a payment or a great deal.
    function test_any_amount_of_gas() public {
        bytes32 a = plan(); vm.warp(civil(2027, 2, 22)); assertEq(marksOf(a, 5_000, 130_000, 250), 0); c.weigh(300_000); assertGt(marksOf(a, 5_000, 460_000, 1_000), 0);
    }
    function marksOf(bytes32 a, uint256 from, uint256 until, uint256 step) internal returns (uint256 marked) {
        uint256 snap = vm.snapshotState(); uint256 paid;
        for (uint256 g = from; g < until; g += step) { uint256 what = comeWith(a, g); if (what == 1) paid++; if (what == 2) marked++; vm.revertToState(snap); }
        assertGt(paid, 0);
    }
    /// 1 where the month was paid, 2 where it was marked, 0 where the visit failed.
    function comeWith(bytes32 a, uint256 g) internal returns (uint256) {
        bytes32 was = stateOf(a); uint256 had = c.balanceOf(to); bytes memory d = abi.encodeCall(m.charge, (one(a)));
        vm.cool(address(m)); vm.cool(address(c)); vm.recordLogs(); vm.prank(to); (bool ok, bytes memory r) = address(m).call{gas: g}(d);
        if (ok && abi.decode(r, (uint256)) == 5e6) { assertEq(c.balanceOf(to) - had, 5e6); assertTrue(stateOf(a) != was); return 1; }
        assertEq(stateOf(a), was); assertEq(c.balanceOf(to), had); if (!ok) return 0;
        Vm.Log[] memory l = vm.getRecordedLogs(); assertEq(l.length, 1); assertEq(l[0].topics[0], Monthly.Missed.selector); return 2;
    }
}
