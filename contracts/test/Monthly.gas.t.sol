// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test, Vm} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";

/// A coin behind a proxy, reading as many cold words for a payment as USDC does, and more on demand.
contract CoinLogic {
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;
    mapping(uint256 => uint256) flags;
    uint256 public more;
    event Transfer(address indexed from, address indexed to, uint256 value);
    function set(uint256 n) external { more = n; }
    function mint(address a, uint256 v) external { balanceOf[a] += v; }
    function empty(address a) external { balanceOf[a] = 0; }
    function approve(address s, uint256 v) external returns (bool) { allowance[msg.sender][s] = v; return true; }
    function transferFrom(address f, address t, uint256 v) external returns (bool) {
        uint256 n = more;
        for (uint256 i; i < 2 + n; i++) require(flags[i] == 0);
        allowance[f][msg.sender] -= v;
        balanceOf[f] -= v;
        balanceOf[t] += v;
        emit Transfer(f, t, v);
        return true;
    }
}
contract CoinProxy {
    address immutable logic = address(new CoinLogic());
    fallback() external {
        address l = logic;
        assembly {
            calldatacopy(0, 0, calldatasize())
            let ok := delegatecall(gas(), l, 0, calldatasize(), 0, 0)
            returndatacopy(0, 0, returndatasize())
            switch ok case 0 { revert(0, returndatasize()) } default { return(0, returndatasize()) }
        }
    }
}

contract MonthlyGasTest is Test {
    CoinLogic c;
    Monthly m;
    address reader = address(0x4EAD);
    address to = address(0xB0B);

    function setUp() public {
        vm.warp(1798434000);
        c = CoinLogic(address(new CoinProxy()));
        m = new Monthly(IERC20(address(c)));
        c.mint(reader, 1e12);
        vm.prank(reader);
        c.approve(address(m), type(uint256).max);
    }

    /// How many of the gas limits tried end in a mark that the reader did not pay.
    function marks(uint256 more, bool fresh) internal returns (uint256 n, uint256 paid) {
        c.set(more);
        bytes32[] memory l = new bytes32[](1);
        vm.prank(reader);
        l[0] = m.open(bytes32(more), to, 5e6, 12);
        if (fresh) c.empty(to);
        vm.warp(1798434000 + 28 days);
        uint256 had = c.balanceOf(to);
        uint256 s = vm.snapshotState();
        for (uint256 g = 20_000; g < 400_000; g += 250) {
            vm.cool(address(m));
            vm.cool(address(c));
            vm.recordLogs();
            vm.prank(to);
            (bool ok, bytes memory out) = address(m).call{gas: g}(abi.encodeCall(m.charge, (l)));
            // the recorder keeps what a payment wrote before it was undone; the contract's own entries tell
            (uint256 own, bytes32 topic) = entries(vm.getRecordedLogs());
            bool marked = ok && own == 1 && topic == Monthly.Missed.selector && abi.decode(out, (uint256)) == 0
                && c.balanceOf(to) == had;
            if (marked) n++;
            bool took = ok && own == 1 && topic == Monthly.Charged.selector && abi.decode(out, (uint256)) == 5e6
                && c.balanceOf(to) == had + 5e6;
            if (took && paid == 0) paid = g;
            // whatever the gas: all of it, a mark and nothing moved, or no trace at all
            assertTrue(took || marked || !ok);
            vm.revertToState(s);
        }
        vm.warp(1798434000);
    }

    /// How many entries the contract itself wrote, and the last of them.
    function entries(Vm.Log[] memory logs) internal view returns (uint256 own, bytes32 topic) {
        for (uint256 i; i < logs.length; i++) {
            if (logs[i].emitter != address(m)) continue;
            own++;
            topic = logs[i].topics[0];
        }
    }

    /// At the cost of a payment of USDC, too little gas undoes the visit and marks nobody.
    function test_too_little_gas_marks_nobody() public {
        (uint256 n, uint256 paid) = marks(0, false);
        emit log_named_uint("least gas that takes the month", paid);
        assertEq(n, 0);
        (n, paid) = marks(1, true);
        emit log_named_uint("least gas, payee without a balance", paid);
        assertEq(n, 0);
    }
    /// Whatever the gas and however dear the coin, a visit ends one of three ways: the month taken whole,
    /// a mark with the money and the plan as they were, or no trace at all.
    function test_whatever_the_gas_a_visit_ends_one_of_three_ways(uint256 g, uint256 more, bool fresh) public {
        g = bound(g, 20_000, 400_000);
        more = bound(more, 0, 80);
        c.set(more);
        bytes32[] memory l = new bytes32[](1);
        vm.prank(reader);
        l[0] = m.open(bytes32(more), to, 5e6, 12);
        if (fresh) c.empty(to);
        vm.warp(1798434000 + 28 days);
        uint256 had = c.balanceOf(to);
        uint256 left = c.balanceOf(reader);
        (uint24 last, uint40 at) = seen(l[0]);
        vm.cool(address(m));
        vm.cool(address(c));
        vm.recordLogs();
        vm.prank(to);
        (bool ok, bytes memory out) = address(m).call{gas: g}(abi.encodeCall(m.charge, (l)));
        (uint256 own, bytes32 topic) = entries(vm.getRecordedLogs());
        (uint24 last1, uint40 at1) = seen(l[0]);
        if (ok && abi.decode(out, (uint256)) == 5e6) {
            assertEq(own, 1);
            assertEq(topic, Monthly.Charged.selector);
            assertEq(c.balanceOf(to), had + 5e6);
            assertEq(c.balanceOf(reader), left - 5e6);
            assertEq(last1, last + 1);
            assertEq(at1, block.timestamp);
            return;
        }
        if (ok) {
            assertEq(abi.decode(out, (uint256)), 0);
            assertEq(own, 1);
            assertEq(topic, Monthly.Missed.selector);
        }
        assertEq(c.balanceOf(to), had);
        assertEq(c.balanceOf(reader), left);
        assertEq(last1, last);
        assertEq(at1, at);
    }

    /// The month a plan was last paid for, and when.
    function seen(bytes32 id) internal view returns (uint24 last, uint40 at) {
        (,,, last,, at,) = m.plans(id);
    }

    /// A coin that asks for much more could be starved into a mark; the plan is as it was.
    function test_a_dear_coin_can_be_starved_into_a_mark() public {
        (uint256 n, uint256 paid) = marks(60, false);
        emit log_named_uint("marks", n);
        emit log_named_uint("least gas", paid);
        assertGt(n, 0);
    }
}
