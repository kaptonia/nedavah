// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";

/// A party whose wallet is a contract. It does what it is told, and forgives what does not work.
contract Party {
    function run(address t, bytes calldata d) external returns (bool ok, bytes memory r) { (ok, r) = t.call(d); }
}

/// A coin that, before it moves anything and when a permission is handed to it, tells the parties,
/// who then do the next thing of a script at Monthly, as deep as the script goes. The amount of
/// each plan is one bit, so what moves names its plan. It keeps its own account of every month.
contract TellingCoin {
    Monthly public m;
    Party public reader;
    Party public payee;
    uint256 public script;
    uint256 public plans;
    uint256 depth;
    bytes32[] public ids;
    mapping(uint256 bit => mapping(uint256 month => uint256)) public times;
    mapping(uint256 bit => uint256) public total;
    mapping(uint256 bit => uint256) public lastAt;
    mapping(bytes32 id => bool) public gone;
    bool public tooSoon;

    function set(Monthly m_, Party r, Party p) external { (m, reader, payee) = (m_, r, p); }
    function tell(uint256 s) external { script = s; }

    function transferFrom(address f, address t, uint256 v) external returns (bool) {
        require(f == address(reader) && t == address(payee));
        uint256 how = _next() % 8;
        _tell();
        if (how == 0) return false;
        require(how != 1);
        times[v][m.monthOf(block.timestamp)]++;
        total[v]++;
        if (lastAt[v] != 0 && block.timestamp < lastAt[v] + 21 days) tooSoon = true;
        lastAt[v] = block.timestamp;
        return true;
    }

    function permit(address, address, uint256, uint256, uint8, bytes32, bytes32) external { _tell(); }

    function _next() private returns (uint256 x) { x = script & 0xff; script >>= 8; }

    function _tell() private {
        if (depth == 3) return;
        depth++;
        act();
        act();
        depth--;
    }

    /// The next thing of the script, by whichever party it belongs to.
    function act() public {
        uint256 x = _next();
        uint256 k = x % 8;
        uint256 n = ids.length;
        bytes32[] memory l;
        if (k < 2) { // the payee comes for all, in one order or the other
            l = new bytes32[](n);
            for (uint256 i; i < n; i++) l[i] = ids[k == 0 ? i : n - 1 - i];
            payee.run(address(m), abi.encodeCall(m.charge, (l)));
        } else if (k < 4) { // either ends one
            if (n == 0) return;
            l = new bytes32[](1);
            l[0] = ids[(x >> 3) % n];
            (bool ok,) = (k == 2 ? reader : payee).run(address(m), abi.encodeCall(m.cancel, (l)));
            if (ok) gone[l[0]] = true;
        } else if (k == 4 && x > 200) {
            (bool ok,) = payee.run(address(m), abi.encodeCall(m.cancelAll, (address(payee))));
            for (uint256 i; ok && i < n; i++) gone[ids[i]] = true;
        } else if (k < 7 && n < 90) {
            uint256 p = plans++;
            bytes memory d = k == 5
                ? abi.encodeCall(m.open, (bytes32(p), address(payee), uint96(1) << uint96(p), 3))
                : abi.encodeCall(m.openWithPermit, (bytes32(p), address(payee), uint96(1) << uint96(p), 3, 0, 0, 0, 0, 0));
            (bool ok, bytes memory r) = reader.run(address(m), d);
            if (ok) ids.push(abi.decode(r, (bytes32)));
        }
    }
}

/// If the coin came to tell sender and receiver of a payment before making it, and either could
/// act at once, at any entry and from within one another, the bounds of a plan would still hold.
contract MonthlyHooksTest is Test {
    TellingCoin c;
    Monthly m;
    Party reader;
    Party payee;

    function setUp() public {
        vm.warp(1798434000);
        c = new TellingCoin();
        m = new Monthly(IERC20(address(c)));
        reader = new Party();
        payee = new Party();
        c.set(m, reader, payee);
        c.tell(5 | 7 << 8 | 7 << 16 | 7 << 24);
        c.act();
        assertEq(c.plans(), 1);
    }

    function testFuzz_the_bounds_hold_from_inside_a_payment(uint256[12] calldata scripts, uint32[12] calldata gaps) public {
        for (uint256 i; i < 12; i++) {
            vm.warp(block.timestamp + gaps[i] % 25 days);
            c.tell(scripts[i]);
            uint256 n = c.plans();
            uint256[] memory had = new uint256[](n);
            bool[] memory over = new bool[](n);
            for (uint256 p; p < n; p++) (had[p], over[p]) = (c.total(1 << p), ended(p));
            c.act();
            uint256 month = m.monthOf(block.timestamp);
            for (uint256 p; p < c.plans(); p++) {
                assertLe(c.times(1 << p, month), 1, "twice in a month");
                assertLe(c.total(1 << p), 3, "more than agreed");
                if (c.gone(m.idOf(address(reader), bytes32(p)))) assertTrue(ended(p), "ended, and back again");
                if (p < n && over[p]) assertEq(c.total(1 << p), had[p], "after the end");
            }
            assertFalse(c.tooSoon());
        }
    }

    function ended(uint256 p) internal view returns (bool) {
        (address who,,,, uint24 end,, uint8 round) = m.plans(m.idOf(address(reader), bytes32(p)));
        return who != address(0) && (end == 0 || round != m.rounds(address(payee)));
    }

    /// A number opened from inside its own permission is used by then: the whole call is undone, and
    /// the number is free again.
    function test_a_number_used_between_the_permission_and_the_opening() public {
        InPermit x = new InPermit();
        Monthly n = new Monthly(IERC20(address(x)));
        assertFalse(x.go(n));
        (address who,,,,,,) = n.plans(n.idOf(address(x), 0));
        assertEq(who, address(0));
        assertEq(x.moved(), 0);
        x.quietly();
        assertTrue(x.go(n));
        assertEq(x.moved(), 1);
    }
}

/// A coin that is also the reader, and opens the same number while it is handed the permission.
contract InPermit {
    Monthly m;
    bool quiet;
    uint256 public moved;
    function quietly() external { quiet = true; }
    function go(Monthly m_) external returns (bool ok) {
        m = m_;
        (ok,) = address(m).call(abi.encodeCall(m.openWithPermit, (0, address(0xB0B), 1, 3, 0, 0, 0, 0, 0)));
    }
    function permit(address, address, uint256, uint256, uint8, bytes32, bytes32) external { if (!quiet) m.open(0, address(0xB0B), 1, 3); }
    function transferFrom(address, address, uint256) external returns (bool) { moved++; return true; }
}

/// Everything in one go: a payee and a reader that act together inside a single call.
contract Together {
    function run(Monthly m, Party r, Party p, bytes32 salt) external returns (bytes32 a, bytes32 b, uint256 got) {
        bytes memory o;
        bool ok;
        (ok, o) = r.run(address(m), abi.encodeCall(m.open, (salt, address(p), 5, 12)));
        require(ok);
        a = abi.decode(o, (bytes32));
        bytes32[] memory l = new bytes32[](1);
        l[0] = a;
        (ok, o) = p.run(address(m), abi.encodeCall(m.charge, (l)));
        require(ok);
        got = abi.decode(o, (uint256));
        (ok,) = r.run(address(m), abi.encodeCall(m.cancel, (l)));
        require(ok);
        (ok,) = p.run(address(m), abi.encodeCall(m.cancelAll, (address(p))));
        require(ok);
        (ok,) = r.run(address(m), abi.encodeCall(m.open, (salt, address(p), 5, 12)));
        require(!ok); // a number is used once
        (ok, o) = r.run(address(m), abi.encodeCall(m.open, (bytes32(uint256(salt) + 1), address(p), 7, 12)));
        require(ok);
        b = abi.decode(o, (bytes32));
        l = new bytes32[](2);
        (l[0], l[1]) = (a, b);
        (ok, o) = p.run(address(m), abi.encodeCall(m.charge, (l)));
        require(ok);
        got += abi.decode(o, (uint256));
    }
}

contract Tame {
    mapping(address => uint256) public balanceOf;
    function transferFrom(address, address t, uint256 v) external returns (bool) { balanceOf[t] += v; return true; }
}

contract MonthlyTogetherTest is Test {
    /// Open, take, end, end all, open again, take again: two first months are paid and nothing else,
    /// the first plan is over and the second goes on.
    function test_every_entry_in_one_call() public {
        vm.warp(1798434000);
        Tame c = new Tame();
        Monthly m = new Monthly(IERC20(address(c)));
        (Party r, Party p) = (new Party(), new Party());
        (bytes32 a, bytes32 b, uint256 got) = new Together().run(m, r, p, 0);
        assertEq(got, 0);
        assertEq(c.balanceOf(address(p)), 12);
        vm.warp(1798434000 + 28 days);
        bytes32[] memory l = new bytes32[](2);
        (l[0], l[1]) = (a, b);
        vm.prank(address(p));
        assertEq(m.charge(l), 7);
    }
}
