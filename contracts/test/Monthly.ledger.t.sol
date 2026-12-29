// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test, Vm} from "forge-std/Test.sol";
import {Monthly, IERC20} from "../src/Monthly.sol";
import {FiatLogic, FiatCoin} from "./support/FiatCoin.sol";

contract Firm {
    mapping(address => bool) public holds; mapping(address => bool) managers; address public ledger = address(new FirmLedger());
    function seat(address a, bool on) external { holds[a] = on; }
    function manage(address a, bool on) external { managers[a] = on; }
    function managerOf(address a) external view returns (bool, uint32, string[] memory) { return (managers[a], 1, new string[](0)); }
}
contract FirmLedger { address public immutable company = msg.sender; }
/// A payee that is its own company and says yes to all, or no, or nonsense, or now this now that.
contract Fickle {
    uint256 public mood; function be(uint256 k) external { mood = k; }
    function company() external view returns (address) { uint256 k = mood; if (k == 1) assembly { return(0, 400000) } if (k == 2) assembly { invalid() } return address(this); }
    function holds(address) external view returns (bool) { return mood == 0 || (mood == 4 && gasleft() % 2 == 1); }
    function managerOf(address) external pure returns (bool, uint32, string[] memory t) { return (false, 0, t); }
}

/// Everybody who can come near a plan, in any order, with a second set of books. The books are
/// kept from the terms and the calendar alone; each call is foretold from them, and what the
/// contract did is read from the coin and the logs and held against them.
contract Everybody is Test {
    struct Book { address payer; address to; uint256 amount; uint256 first; uint256 end; uint256 at; uint256 last; uint256 round; uint256 sum; uint256 taken; bool over; }
    FiatLogic public c; Monthly public m; Fickle public fickle; Firm[2] public firms;
    uint256[4] keys = [uint256(0xA1), 0xA2, 0xA3, 0xA4]; address[] public readers; address[] public payees; address[] public others;
    bytes32[] public ids; mapping(bytes32 => Book) books; mapping(address => uint256) public bal; mapping(address => uint256) public allow; mapping(address => uint256) round;
    mapping(string => uint256) public did; uint256 month = 2026 * 12 + 11; uint256 monthAt = 1796083200; uint256 monthLen = 31 days; // December 2026

    constructor(FiatLogic c_, Monthly m_) {
        c = c_; m = m_; fickle = new Fickle(); firms[0] = new Firm(); firms[1] = new Firm();
        for (uint256 i; i < 4; i++) { address r = vm.addr(keys[i]); readers.push(r); others.push(r); c.mint(r, 1e10); bal[r] = 1e10; c.set(r, address(m), 1e10); allow[r] = 1e10; }
        payees = [address(0xA000), address(0xA001), firms[0].ledger(), firms[1].ledger(), address(fickle), readers[3]];
        others.push(address(0xBAD)); others.push(address(0x5EA1)); others.push(address(0x5EA2)); others.push(address(firms[0])); others.push(address(firms[1])); for (uint256 i; i < 6; i++) others.push(payees[i]);
        firms[0].seat(address(0x5EA1), true); firms[1].manage(address(0x5EA2), true); firms[1].seat(readers[0], true);
    }
    function ids_() external view returns (uint256) { return ids.length; }
    function book(bytes32 id) external view returns (Book memory) { return books[id]; }
    function readerCount() external view returns (uint256) { return readers.length; }
    function payeeCount() external view returns (uint256) { return payees.length; }

    // ---- the calendar, one month after the other

    function len(uint256 mo) internal pure returns (uint256) { uint256 y = mo / 12; uint256 k = mo % 12; return (k == 1 ? (y % 400 == 0 || (y % 4 == 0 && y % 100 != 0) ? 29 : 28) : k == 3 || k == 5 || k == 8 || k == 10 ? 30 : 31) * 1 days; }
    function go(uint256 t) internal { if (t < vm.getBlockTimestamp()) return; vm.warp(t); while (t >= monthAt + monthLen) { monthAt += monthLen; month++; monthLen = len(month); } }
    function wait_(uint32 s) external { go(vm.getBlockTimestamp() + bound(s, 0, 12 days)); }
    /// To the edge of the next month, or the midnight its 22nd begins.
    function toEdge(uint8 k) external { if (k >= 128) return; uint256 e = monthAt + monthLen; if (k % 4 == 3) e += 21 days; go(k % 4 == 0 ? e - 1 : k % 4 == 2 ? e + 1 : e); did["edge"]++; }
    /// To 21 days after a payment, or a second short of it.
    function toApart(uint256 i, bool short) external { if (ids.length == 0) return; go(books[ids[i % ids.length]].at + 21 days - (short ? 1 : 0)); }

    // ---- wallets, the coin, the company

    function wallet(uint8 who, uint8 k, uint96 v) external { address r = readers[who % 4]; k %= 6; if (k == 0) { c.mint(r, v % 1e10); bal[r] += v % 1e10; } else if (k == 1) { uint256 x = v % (bal[r] + 1); c.burn(r, x); bal[r] -= x; } else if (k == 2) { c.set(r, address(m), v % 1e9); allow[r] = v % 1e9; } else { c.set(r, address(m), 1e11); allow[r] = 1e11; } }
    function coin(uint8 k) external { k %= 16; if (k == 0) c.pause(true); else if (k == 1) c.list(address(m), true); else if (k < 4) c.list(others[k], true); else if (k == 4) c.list(payees[0], true); else if (k == 5) c.list(payees[2], true); else { c.pause(false); c.list(address(m), false); c.list(others[2], false); c.list(others[3], false); c.list(payees[0], false); c.list(payees[2], false); } }
    function people(uint8 f, uint8 who, uint8 k) external { Firm x = firms[f % 2]; address a = others[who % others.length]; if (k % 2 == 0) x.seat(a, k % 4 == 0); else x.manage(a, k % 4 == 1); }
    function mood(uint8 k) external { fickle.be(k % 5); }

    // ---- opening

    function pays(address from, address to, uint256 v) internal view returns (bool) { return !c.paused() && !c.listed(address(m)) && !c.listed(from) && !c.listed(to) && allow[from] >= v && bal[from] >= v; }
    struct Ask { address r; address to; uint96 amount; uint8 months; bytes32 salt; uint256 key; bytes32 id; bytes d; }
    function open(uint8 who, uint8 whom, uint96 amount, uint8 months, uint8 salt, uint8 odd) external {
        Ask memory q; q.key = keys[who % 4]; q.r = readers[who % 4]; q.to = payees[whom % payees.length]; q.amount = uint96(bound(amount, 1, 1e8)); q.months = uint8(bound(months, 1, 12)); q.salt = bytes32(uint256(salt % 24));
        if (odd % 16 == 0) q.amount = 0; if (odd % 16 == 1) q.months = 0; if (odd % 16 == 2) q.months = uint8(13 + uint256(odd) * 242 / 255); if (odd % 16 == 3) q.to = address(0); if (odd % 16 == 4) q.to = q.r;
        uint256 kept = allow[q.r]; q.id = keccak256(abi.encode(q.r, q.salt));
        if (odd % 3 == 0) kept = permission(q, odd); else q.d = abi.encodeCall(m.open, (q.salt, q.to, q.amount, q.months));
        bool good = q.to != address(0) && q.to != q.r && q.amount != 0 && q.months != 0 && q.months < 13 && books[q.id].payer == address(0) && pays(q.r, q.to, q.amount);
        vm.recordLogs(); vm.prank(q.r); (bool ok, bytes memory out) = address(m).call(q.d); assertEq(ok, good, "opening");
        if (!ok) { allow[q.r] = kept; did["not opened"]++; return; }
        assertEq(abi.decode(out, (bytes32)), q.id); ids.push(q.id); books[q.id] = Book(q.r, q.to, q.amount, month, month + q.months - 1, vm.getBlockTimestamp(), month, round[q.to], 0, 0, false); read(vm.getRecordedLogs(), q.amount, true); did["opened"]++;
    }
    /// The signed way in; returns the allowance that stands if the opening fails.
    function permission(Ask memory q, uint8 odd) internal returns (uint256 kept) {
        kept = allow[q.r]; uint256 value = uint256(q.amount) * q.months; uint256 until = odd % 2 == 0 ? type(uint256).max : vm.getBlockTimestamp() - 1; (uint8 v, bytes32 a, bytes32 b) = vm.sign(q.key, c.digest(q.r, address(m), value, until));
        if (!c.paused() && odd % 2 == 0) allow[q.r] = value; if (odd % 5 == 0) try c.permit(q.r, address(m), value, until, v, a, b) { kept = value; } catch {}
        q.d = abi.encodeCall(m.openWithPermit, (q.salt, q.to, q.amount, q.months, value, until, v, a, b));
    }

    // ---- taking

    function named(address to, uint256 seed) internal view returns (bytes32[] memory l) {
        uint256 k; l = new bytes32[](ids.length + 2); for (uint256 i; i < ids.length; i++) if (books[ids[i]].to == to && (seed >> (i % 200)) % 8 != 7) l[k++] = ids[i];
        if (k != 0 && seed % 3 == 0) { l[k] = l[seed % k]; k++; } if (ids.length != 0 && seed % 5 == 0) l[k++] = seed % 25 == 0 ? bytes32(seed) : ids[seed % ids.length]; assembly { mstore(l, k) }
    }
    function person(address to, address who) internal view returns (bool) { for (uint256 i; i < 2; i++) if (to == firms[i].ledger()) { (bool b,,) = firms[i].managerOf(who); return b || firms[i].holds(who); } return to == address(fickle) && fickle.mood() == 0; }
    function comes(address to, uint8 who, uint256 seed) internal view returns (address) { if (seed % 4 == 0) return others[who % others.length]; if (to == firms[0].ledger()) return address(0x5EA1); if (to == firms[1].ledger()) return address(0x5EA2); return to; }
    /// Every payee comes, each for most of its own.
    function harvest(uint256 seed) external { for (uint8 i; i < 6; i++) visit(i, 0, uint256(keccak256(abi.encode(seed, i))) | 256); }
    function charge(uint8 whom, uint8 who, uint256 seed) external { visit(whom, who, seed); }
    function visit(uint8 whom, uint8 who, uint256 seed) internal {
        address to = payees[whom % payees.length]; bytes32[] memory l = named(to, seed); address by = comes(to, who, seed >> 8); bool let_ = true; bool maybe;
        for (uint256 i; i < l.length; i++) { address t = books[l[i]].to; if (t == address(0)) let_ = false; else if (by != t && !person(t, by)) { if (t == address(fickle) && fickle.mood() == 4) maybe = true; else let_ = false; } }
        vm.recordLogs(); vm.prank(by); (bool ok, bytes memory out) = address(m).call{gas: 30e6}(abi.encodeCall(m.charge, (l)));
        if (!maybe || !let_) assertEq(ok, let_, "who may take"); if (!ok) { did["refused"]++; return; }
        // what the books foretell, plan by plan in the order named
        (uint256 want, uint256 marks) = foretold(l);
        assertEq(abi.decode(out, (uint256)), want, "taken"); (uint256 n, uint256 missed) = read(vm.getRecordedLogs(), want, false); assertEq(missed, marks, "marked"); did["taken"] += n; did["missed"] += marks; did["visits"]++;
    }
    function foretold(bytes32[] memory l) internal returns (uint256 want, uint256 marks) {
        for (uint256 i; i < l.length; i++) {
            Book storage b = books[l[i]]; bool late = b.last < month && month <= b.end && !b.over && b.round == round[b.to]; if (late && vm.getBlockTimestamp() >= monthAt + 21 days) assertGe(vm.getBlockTimestamp(), b.at + 21 days, "from the 22nd everybody"); if (!late || vm.getBlockTimestamp() < b.at + 21 days) continue; if (pays(b.payer, b.to, b.amount)) { want += b.amount; bal[b.payer] -= b.amount; allow[b.payer] -= b.amount; bal[b.to] += b.amount; b.last = month; b.at = vm.getBlockTimestamp(); b.taken++; } else marks++;
        }
    }
    /// Every payment in the logs, held against the terms of its plan and nothing else.
    mapping(bytes32 => mapping(uint256 => bool)) inMonth; mapping(bytes32 => uint256) paidAt;
    function read(Vm.Log[] memory g, uint256 want, bool opening) internal returns (uint256 n, uint256 missed) {
        uint256 all; for (uint256 i; i < g.length; i++) {
            if (g[i].emitter == address(c)) continue; if (g[i].topics[0] == Monthly.Missed.selector) { missed++; continue; } if (g[i].topics[0] != Monthly.Charged.selector) { assertTrue(opening && g[i].topics[0] == Monthly.Opened.selector); continue; }
            all += one(g[i - 1], g[i], opening); n++;
        }
        assertEq(all, want);
    }

    function one(Vm.Log memory t, Vm.Log memory x, bool opening) internal returns (uint256) {
        bytes32 id = x.topics[1]; Book storage b = books[id]; assertEq(t.emitter, address(c)); assertEq(address(uint160(uint256(t.topics[1]))), b.payer, "from"); assertEq(address(uint160(uint256(t.topics[2]))), b.to, "to"); assertEq(abi.decode(t.data, (uint256)), b.amount, "amount");
        uint256 mo = abi.decode(x.data, (uint256)); assertEq(mo, month, "month"); assertFalse(inMonth[id][mo], "twice in a month"); inMonth[id][mo] = true; assertLe(mo, b.end, "past the end"); assertFalse(b.over, "after the end"); assertEq(b.round, round[b.to], "after all ended");
        if (paidAt[id] != 0) assertGe(vm.getBlockTimestamp() - paidAt[id], 21 days, "apart"); paidAt[id] = vm.getBlockTimestamp(); b.sum += b.amount; assertLe(b.sum, b.amount * (b.end - b.first + 1), "more than agreed");
        if (opening) { bal[b.payer] -= b.amount; allow[b.payer] -= b.amount; bal[b.to] += b.amount; b.taken = 1; } return b.amount;
    }

    // ---- ending

    function ends(address to, address who) internal view returns (bool) { if (who == to) return true; for (uint256 i; i < 2; i++) if (to == firms[i].ledger()) return who == address(firms[i]); return false; }
    function cancel(uint8 whom, uint8 who, uint256 seed) external {
        if (seed % 4 != 0) return; address to = payees[whom % payees.length]; bytes32[] memory l = named(to, seed >> 8); address by = others[who % others.length]; bool let_ = true; for (uint256 i; i < l.length; i++) if (by != books[l[i]].payer && (books[l[i]].to == address(0) || !ends(books[l[i]].to, by))) let_ = false;
        vm.recordLogs(); vm.prank(by); (bool ok,) = address(m).call{gas: 30e6}(abi.encodeCall(m.cancel, (l))); assertEq(ok, let_, "who may end"); if (!ok) return; uint256 n; for (uint256 i; i < l.length; i++) if (!books[l[i]].over) { books[l[i]].over = true; n++; } assertEq(vm.getRecordedLogs().length, n, "each told once"); did["ended"] += n;
    }
    /// A reader, at any moment, ends one of theirs.
    function stop(uint256 i) external { if (ids.length == 0 || i % 10 != 0) return; i /= 10; bytes32[] memory l = new bytes32[](1); l[0] = ids[i % ids.length]; vm.prank(books[l[0]].payer); m.cancel{gas: 60_000}(l); books[l[0]].over = true; did["stopped"]++; }
    function cancelAll(uint8 whom, uint8 who, uint8 seed) external { if (seed % 16 > 3) return; address to = payees[whom % payees.length]; address by = others[who % others.length]; if (seed % 4 == 0) by = to; bool let_ = ends(to, by) && round[to] < 255; vm.prank(by); (bool ok,) = address(m).call{gas: 30e6}(abi.encodeCall(m.cancelAll, (to))); assertEq(ok, let_, "who may end all"); if (ok) { round[to]++; did["all ended"]++; } }
}

contract MonthlyLedgerTest is Test {
    Everybody h; FiatLogic c; Monthly m;
    function setUp() public { vm.warp(1798434000); c = FiatLogic(address(new FiatCoin(address(new FiatLogic())))); m = new Monthly(IERC20(address(c))); h = new Everybody(c, m); targetContract(address(h)); }
    /// forge-config: default.invariant.fail-on-revert = true
    function invariant_the_contract_and_the_books_agree() public view {
        assertEq(c.balanceOf(address(m)), 0, "the contract holds coins");
        for (uint256 i; i < h.readerCount(); i++) { address r = h.readers(i); assertEq(c.balanceOf(r), h.bal(r), "a reader's coins"); assertEq(c.allowance(r, address(m)), h.allow(r), "a reader's allowance"); }
        for (uint256 i; i < h.payeeCount(); i++) assertEq(c.balanceOf(h.payees(i)), h.bal(h.payees(i)), "a payee's coins");
        for (uint256 i; i < h.ids_(); i++) plan(h.ids(i));
    }
    function plan(bytes32 id) internal view {
        Everybody.Book memory b = h.book(id); assertEq(b.sum, b.taken * b.amount);
        { (address p, uint96 a, address t,,,,) = m.plans(id); assertEq(p, b.payer); assertEq(a, b.amount, "the amount"); assertEq(t, b.to, "the payee"); }
        { (,,, uint24 last, uint24 end, uint40 at, uint8 round) = m.plans(id); assertEq(last, b.last, "the month taken"); assertEq(end, b.over ? 0 : b.end, "the end"); assertEq(at, b.at, "the time"); assertEq(round, b.round, "the round"); }
    }
}
