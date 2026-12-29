// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test, Vm} from "forge-std/Test.sol";
import {CompanyPlans, IPlans} from "./CompanyPlans.sol";
import {GaleedSuccessionBook} from "./GaleedSuccessionBook.sol";
import {IMonthly, RealCoin} from "./Real.t.sol";
import {Chelek} from "../src/Chelek.sol";

/// Two companies of the standard, founded by the same three people, and a person, all supported
/// by three readers: seats change hands, managers come and go, everybody changes key, proposals
/// are posted, objected to, executed or left to lapse, a company names its successor, and time
/// passes. Beside it a register kept here from the moves alone: who holds how many seats, whose
/// record is appointed, which key belongs to which record, what every plan has paid. No answer
/// of a company is used to foretell what Monthly does; where the two are compared, it is to see
/// that this register is the company's.
contract Years is CompanyPlans {
    event Charged(bytes32 indexed id, uint24 month);
    event Missed(bytes32 indexed id, uint24 month);

    GaleedSuccessionBook internal book = GaleedSuccessionBook(0x3dB7c505dd25361F1A66f6c5Bd96b48df27f668c);
    Chelek[2] internal firm;
    address[3] internal payees; // the two ledgers and a person
    address[3] internal readers;
    address[] internal people; // everybody who may hold a seat, manage or hand on a record
    address[] internal all; // they, the readers, the companies and their organs
    mapping(string => uint256) public did;

    // the register
    mapping(uint256 => mapping(address => uint256)) internal seats;
    mapping(uint256 => mapping(address => uint256)) internal appointed; // by record: the count of the appointment, zero where none
    mapping(uint256 => mapping(address => uint256)) internal turns; // by record: appointments and dismissals so far
    mapping(address => address) internal recordOf; // the first key of the record a key belongs to, zero for its own
    mapping(address => address) internal keyOf; // by record: the key in office, zero for the first
    mapping(address => bool) internal used; // has handed a record on, or taken one up
    mapping(uint256 => bool) internal closed;

    struct Plan { address payer; uint256 payee; uint256 amount; uint256 first; uint256 end; uint256 last; uint256 at; uint256 sum; bool over; }
    bytes32[] internal ids;
    mapping(bytes32 => Plan) internal books;
    mapping(address => uint256) internal bal;
    mapping(address => uint256) internal allow;
    uint256[3] internal paid;
    uint256[3] internal out;
    uint256[3] internal rounds;

    enum Order { Cancel, CancelAll, Appoint, Succeed, Charge }
    struct Motion { uint256 firm; uint256 id; address by; uint256 turn; Order order; bytes32[] list; address who; bool dead; }
    Motion[] internal motions;

    // the calendar, walked month by month
    uint256 internal year = 1970;
    uint256 internal month; // 0 is January
    uint256 internal starts;

    constructor() {
        vm.etch(address(book), address(new GaleedSuccessionBook()).code);
        setUpPlans();
        firm[0] = co;
        CharterValues memory v = defaultCharter();
        v.charterHash = keccak256("the other company");
        firm[1] = foundCompany(v);
        payees = [firm[0].ledger(), firm[1].ledger(), address(0xA07)];
        readers = [address(0x4EAD1), address(0x4EAD2), address(0x4EAD3)];
        people = [A, B, C];
        for (uint256 i; i < 9; i++) people.push(address(uint160(0x9E0 + i)));
        people.push(readers[2]); // a reader who may come to be of a company
        for (uint256 i; i < people.length; i++) all.push(people[i]);
        all.push(readers[0]);
        all.push(readers[1]);
        all.push(payees[2]);
        for (uint256 i; i < 2; i++) {
            (seats[i][A], seats[i][B], seats[i][C]) = (10, 6, 4);
            all.push(address(firm[i]));
            all.push(firm[i].wallet());
        }
        for (uint256 i; i < 3; i++) {
            address r = readers[i];
            c.mint(r, 1e10);
            vm.prank(r);
            c.approve(address(m), 1e10);
            (bal[r], allow[r]) = (1e10, 1e10);
        }
        walk();
    }

    // ---- the register's answers

    function record(address a) internal view returns (address) {
        return recordOf[a] == address(0) ? a : recordOf[a];
    }

    function inOffice(address a) internal view returns (bool) {
        address k = keyOf[record(a)];
        return k == address(0) ? a == record(a) : a == k;
    }

    /// Of the company: a seat stands under the address, or its record is appointed.
    function isOf(uint256 f, address who) internal view returns (bool) {
        return seats[f][who] != 0 || appointed[f][record(who)] != 0;
    }

    function mayTake(uint256 payee, address who) internal view returns (bool) {
        return who == payees[payee] || (payee < 2 && isOf(payee, who));
    }

    // ---- time

    function length() internal view returns (uint256) {
        if (month == 1) return (year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) ? 29 : 28) * 1 days;
        return (month == 3 || month == 5 || month == 8 || month == 10 ? 30 : 31) * 1 days;
    }

    function walk() internal {
        while (vm.getBlockTimestamp() >= starts + length()) {
            starts += length();
            if (++month == 12) (month, year) = (0, year + 1);
        }
    }

    function monthNow() internal view returns (uint256) {
        return year * 12 + month;
    }

    function goTo(uint256 t) internal {
        if (t > vm.getBlockTimestamp()) vm.warp(t);
        walk();
    }

    function time(uint256 x) public {
        uint256 k = x % 8;
        x >>= 8;
        uint256 next = starts + length();
        if (k < 2) goTo(vm.getBlockTimestamp() + x % 12 days);
        else if (k == 2) goTo(next - x % 2);
        else if (k < 5) goTo(next + 21 days - x % 2);
        else if (ids.length != 0) goTo(books[lately(x >> 1)].at + 21 days - x % 2);
    }

    // ---- readers

    /// One of the plans opened lately, more often than not.
    function lately(uint256 x) internal view returns (bytes32) {
        uint256 n = ids.length;
        return n > 20 && x % 4 != 0 ? ids[n - 1 - (x >> 2) % 20] : ids[(x >> 2) % n];
    }

    function open(uint256 x) public {
        address r = readers[x % 3];
        uint256 p = (x >> 8) % 5 % 3;
        uint256 n = 1 + (x >> 16) % 12;
        uint256 v = 1 + (x >> 32) % 1e8;
        bool good = bal[r] >= v && allow[r] >= v;
        bytes32 salt = bytes32(ids.length + did["not opened"]);
        vm.prank(r);
        (bool ok, bytes memory a) = address(m).call(abi.encodeCall(m.open, (salt, payees[p], uint96(v), uint8(n))));
        assertEq(ok, good, "opening");
        if (!ok) {
            did["not opened"]++;
            return;
        }
        bytes32 id = abi.decode(a, (bytes32));
        ids.push(id);
        books[id] = Plan(r, p, v, monthNow(), monthNow() + n - 1, monthNow(), vm.getBlockTimestamp(), v, false);
        pay(r, p, v);
        did["opened"]++;
    }

    function pay(address r, uint256 p, uint256 v) internal {
        bal[r] -= v;
        allow[r] -= v;
        paid[p] += v;
    }

    /// The reader ends it, whatever became of the company.
    function leave(uint256 x) public {
        if (ids.length == 0) return;
        bytes32 id = lately(x);
        vm.prank(books[id].payer);
        m.cancel{gas: 40_000}(one(id));
        books[id].over = true;
        did["left"]++;
    }

    function purse(uint256 x) public {
        address r = readers[x % 3];
        uint256 k = (x >> 8) % 6;
        if (k == 0) {
            allow[r] = (x >> 16) % 1e8;
        } else if (k == 1) {
            uint256 v = bal[r] - (x >> 16) % (bal[r] < 1e8 ? bal[r] + 1 : 1e8);
            vm.prank(r);
            c.transfer(address(0xDEAD), v);
            bal[r] -= v;
        } else {
            c.mint(r, 1e10);
            bal[r] += 1e10;
            allow[r] = 1e11;
        }
        vm.prank(r);
        c.approve(address(m), allow[r]);
    }

    // ---- taking

    /// Plans of one payee, now and then another's among them, now and then one of them twice.
    function list(uint256 p, uint256 x) internal view returns (bytes32[] memory l) {
        l = new bytes32[](1 + x % 8);
        uint256 n;
        for (uint256 i; i < 24 && n < l.length && ids.length != 0; i++) {
            bytes32 id = lately(uint256(keccak256(abi.encode(x, i))));
            if (books[id].payee == p || (x >> 8) % 12 == 0) l[n++] = id;
        }
        assembly { mstore(l, n) }
    }

    function charge(uint256 x) public {
        uint256 p = x % 5 % 3;
        bytes32[] memory l = list(p, x >> 8);
        address by = all[(x >> 64) % all.length];
        // most of the time somebody of the company
        if ((x >> 80) % 5 != 0) {
            bool boss = (x >> 88) % 2 == 0;
            for (uint256 i; i < 2 * people.length; i++) {
                address w = people[((x >> 64) + i) % people.length];
                if (p < 2 && boss && i < people.length && seats[p][w] != 0) continue; // a manager without seats, if there is one
                if (mayTake(p, w)) {
                    by = w;
                    break;
                }
            }
            if (p == 2) by = payees[2];
        }
        bool good = true;
        for (uint256 i; i < l.length; i++) good = good && mayTake(books[l[i]].payee, by);
        bool old = !inOffice(by);
        bool seat = p < 2 && seats[p][by] != 0;
        uint256 had = c.balanceOf(by);
        vm.recordLogs();
        vm.prank(by);
        (bool ok, bytes memory a) = address(m).call(abi.encodeCall(m.charge, (l)));
        assertEq(ok, good, "who takes");
        if (!ok) {
            assertEq(bytes4(a), IMonthly.NotAllowed.selector);
            vm.getRecordedLogs();
            did["refused"]++;
            return;
        }
        uint256 sum = taken(l);
        assertEq(abi.decode(a, (uint256)), sum, "the sum taken");
        if (by != payees[2]) assertEq(c.balanceOf(by), by == readers[2] ? bal[by] : had, "who comes gets nothing");
        if (sum == 0 || p == 2) return;
        did[old ? seat ? "taken by a former key with seats" : "taken by a former key of a manager" : seat ? "taken by a holder" : "taken by a manager"]++;
        if (closed[p]) did["taken for a company that named its successor"]++;
    }

    /// Goes through a list that was let in: what each plan owes at this moment by the terms, held
    /// against the marks in the logs, one for one and in their order.
    function taken(bytes32[] memory l) internal returns (uint256 sum) {
        Vm.Log[] memory g = vm.getRecordedLogs();
        uint256 n;
        for (uint256 j; j < g.length; j++) if (g[j].emitter == address(m)) g[n++] = g[j];
        uint256 k;
        for (uint256 i; i < l.length; i++) {
            Plan storage b = books[l[i]];
            if (b.over || monthNow() == b.last || monthNow() > b.end || vm.getBlockTimestamp() < b.at + 21 days) {
                // from the 22nd nobody still waits for the day of the month before
                if (!b.over && monthNow() > b.last && monthNow() <= b.end) assertLt(vm.getBlockTimestamp(), starts + 21 days, "the 22nd");
                continue;
            }
            bool goes = bal[b.payer] >= b.amount && allow[b.payer] >= b.amount;
            assertLt(k, n, "no mark");
            assertEq(g[k].topics[0], goes ? Charged.selector : Missed.selector, "which mark");
            assertEq(g[k].topics[1], l[i], "whose mark");
            assertEq(abi.decode(g[k].data, (uint256)), monthNow(), "which month");
            k++;
            if (!goes) {
                did["missed"]++;
                continue;
            }
            (b.last, b.at) = (monthNow(), vm.getBlockTimestamp());
            b.sum += b.amount;
            sum += b.amount;
            pay(b.payer, b.payee, b.amount);
            assertLe(b.sum, b.amount * (b.end - b.first + 1), "more than agreed");
        }
        assertEq(k, n, "a mark too many");
    }

    // ---- seats, managers, keys

    function move(uint256 x) public {
        uint256 f = x % 2;
        address from = holder(f, x >> 8);
        address to = (x >> 16) % 12 == 0 ? address(firm[1 - f]) : people[(x >> 24) % people.length];
        uint256 n = (x >> 40) % 3 == 0 ? seats[f][from] : 1 + (x >> 48) % 4;
        if (to == address(firm[1 - f])) n = 1;
        bool good = inOffice(from) && to != from && n != 0 && n <= seats[f][from];
        vm.prank(from);
        (bool ok,) = address(firm[f]).call(abi.encodeCall(Chelek.transferSeats, (to, n)));
        assertEq(ok, good, "a move of seats");
        if (!ok) return;
        seats[f][from] -= n;
        seats[f][to] += n;
        did["seats moved"]++;
    }

    function holder(uint256 f, uint256 x) internal view returns (address a) {
        for (uint256 i; i < people.length; i++) {
            a = people[(x + i) % people.length];
            if (seats[f][a] != 0) return a;
        }
    }

    function dismiss(uint256 x) public {
        uint256 f = x % 2;
        address by = (x >> 8) % 4 == 0 ? people[(x >> 16) % people.length] : holder(f, x >> 16);
        address who = people[(x >> 24) % people.length];
        for (uint256 i; i < people.length && appointed[f][record(who)] == 0; i++) who = people[((x >> 24) + i) % people.length];
        bool good = inOffice(by) && seats[f][by] != 0;
        vm.prank(by);
        (bool ok,) = address(firm[f]).call(abi.encodeCall(Chelek.dismiss, (who)));
        assertEq(ok, good, "a dismissal");
        if (!ok) return;
        if (appointed[f][record(who)] != 0) did["dismissed"]++;
        turns[f][record(who)]++;
        appointed[f][record(who)] = 0;
    }

    /// A key names the next one; that one takes the record up at once, or never. It may be the key
    /// of somebody with seats or an appointment of their own.
    function changeKey(uint256 x) public {
        address from = people[x % people.length];
        address to = people[(x >> 8) % people.length];
        if (!inOffice(from) || from == to || used[to]) return;
        vm.prank(from);
        book.declare(to);
        used[from] = true;
        if ((x >> 16) % 5 == 0) return;
        vm.prank(to);
        book.accede(from);
        used[to] = true;
        recordOf[to] = record(from);
        keyOf[record(from)] = to;
        did["keys changed"]++;
    }

    /// The key in office takes to itself what stands under a former one.
    function gather(uint256 x) public {
        uint256 f = x % 2;
        address from = people[(x >> 8) % people.length];
        for (uint256 i; i < people.length && (seats[f][from] == 0 || inOffice(from)); i++) from = people[((x >> 8) + i) % people.length];
        address to = keyOf[record(from)];
        uint256 n = seats[f][from];
        if (n == 0 || to == address(0) || to == from) return;
        vm.prank(to);
        firm[f].transferSeatsFrom(from, to, n);
        seats[f][from] = 0;
        seats[f][to] += n;
        did["gathered"]++;
    }

    /// Income is paid out of a ledger: Monthly has no part in it.
    function withdraw(uint256 x) public {
        uint256 f = x % 2;
        uint256 had = c.balanceOf(payees[f]);
        firm[f].withdrawFor(people[(x >> 8) % people.length], address(c));
        out[f] += had - c.balanceOf(payees[f]);
        bal[readers[2]] = c.balanceOf(readers[2]); // may be paid as a holder
        if (had != c.balanceOf(payees[f])) did["paid out"]++;
    }

    // ---- what a company does

    function propose(uint256 x) public {
        uint256 f = x % 2;
        address by = (x >> 8) % 3 == 0 ? people[(x >> 16) % people.length] : holder(f, x >> 16);
        if ((x >> 8) % 3 == 1) for (uint256 i; i < people.length; i++) if (appointed[f][record(people[i])] != 0 && inOffice(people[i])) by = people[i];
        Motion memory q;
        (q.firm, q.by) = (f, by);
        uint256 k = (x >> 24) % 64;
        q.order = k < 14 ? Order.Cancel : k < 24 ? Order.CancelAll : k < 46 ? Order.Appoint : k < 47 ? Order.Succeed : Order.Charge;
        uint256 p = (x >> 32) % 8 == 0 ? (x >> 40) % 3 : f;
        address to = address(m);
        bytes memory d;
        if (q.order == Order.Cancel) d = abi.encodeCall(m.cancel, (q.list = list(p, x >> 48)));
        else if (q.order == Order.CancelAll) d = abi.encodeCall(m.cancelAll, (q.who = payees[p]));
        else if (q.order == Order.Charge) d = abi.encodeCall(m.charge, (q.list = list(p, x >> 48)));
        else to = address(firm[f]);
        if (q.order == Order.Appoint) {
            // now and then a company itself, which then takes by proposal
            q.who = (x >> 48) % 4 == 0 ? address(firm[(x >> 56) % 2]) : people[(x >> 56) % people.length];
            d = abi.encodeCall(Chelek.appoint, (q.who, new string[](x % 3)));
        }
        if (q.order == Order.Succeed) d = abi.encodeCall(Chelek.setSuccessor, (address(0x5CC)));
        bool structural = to != address(m);
        if (seats[f][by] == 0) q.turn = appointed[f][record(by)];
        bool good = !closed[f] && inOffice(by) && (seats[f][by] != 0 || (q.turn != 0 && !structural));
        vm.prank(by);
        (bool ok, bytes memory a) = address(firm[f]).call(abi.encodeCall(Chelek.propose, (0, oneCall(to, d), address(0), 0, noIssue(), 0)));
        assertEq(ok, good, "posting");
        if (!ok) return;
        q.id = abi.decode(a, (uint256));
        motions.push(q);
        did["posted"]++;
        uint256 then = (x >> 80) % 8;
        if (then == 0) objectTo(motions.length - 1, x);
        if (then != 1) execute(motions.length - 1, x >> 88);
    }

    /// One posted earlier.
    function resume(uint256 x) public {
        if (motions.length != 0) execute(motions.length - 1 - (x >> 8) % (motions.length < 10 ? motions.length : 10), x >> 16);
    }

    function object(uint256 x) public {
        if (motions.length != 0) objectTo(motions.length - 1 - (x >> 8) % (motions.length < 6 ? motions.length : 6), x);
    }

    function objectTo(uint256 i, uint256 x) internal {
        Motion storage q = motions[i];
        (,,, uint256 deadline,,,,,,,) = firm[q.firm].proposalOf(q.id);
        address by = holder(q.firm, x >> 16);
        bool good = !q.dead && inOffice(by) && vm.getBlockTimestamp() < deadline;
        vm.prank(by);
        (bool ok,) = address(firm[q.firm]).call(abi.encodeCall(Chelek.object, (q.id)));
        assertEq(ok, good, "an objection");
        if (!ok) return;
        q.dead = true;
        did["objected"]++;
    }

    /// Everybody in office affirms; then it is executed at once, at its deadline, or too late.
    function execute(uint256 i, uint256 x) internal {
        Motion memory q = motions[i];
        Chelek f = firm[q.firm];
        uint256 yes;
        for (uint256 j; j < people.length; j++) {
            address a = people[j];
            if (seats[q.firm][a] == 0 || !inOffice(a)) continue;
            yes += seats[q.firm][a];
            if (q.dead || f.hasAffirmed(q.id, a)) continue;
            vm.prank(a);
            f.affirm(q.id);
        }
        (,,, uint256 deadline, uint256 expiry,,,,,,) = f.proposalOf(q.id);
        if (x % 16 == 0) goTo(expiry + 1);
        else if (x % 3 != 0) goTo(deadline);
        uint256 t = vm.getBlockTimestamp();
        bool good = !q.dead && !closed[q.firm] && t <= expiry && (t >= deadline || yes == 20);
        if (q.order == Order.Appoint || q.order == Order.Succeed) good = good && yes > 10;
        if (q.turn != 0) good = good && appointed[q.firm][record(q.by)] == q.turn;
        bool passes = good;
        good = good && lets(q);
        vm.recordLogs();
        vm.prank(all[(x >> 8) % all.length]);
        (bool ok,) = address(f).call(abi.encodeCall(Chelek.executeProposal, (q.id)));
        assertEq(ok, good, "an execution");
        if (!ok) {
            vm.getRecordedLogs();
            did[passes ? "refused to a company" : "not passed"]++;
            return;
        }
        motions[i].dead = true;
        perform(q);
    }

    /// Whether what was ordered is this company's to do.
    function lets(Motion memory q) internal view returns (bool) {
        address self = address(firm[q.firm]);
        if (q.order == Order.CancelAll) return q.who == payees[q.firm] && rounds[q.firm] < 255;
        for (uint256 j; j < q.list.length; j++) {
            uint256 p = books[q.list[j]].payee;
            if (q.order == Order.Cancel ? p != q.firm : !mayTake(p, self)) return false;
        }
        return true;
    }

    function perform(Motion memory q) internal {
        if (q.order == Order.Charge) {
            if (taken(q.list) != 0) did["taken by a company"]++;
        } else if (q.order == Order.Cancel) {
            for (uint256 j; j < q.list.length; j++) books[q.list[j]].over = true;
            did["ended by a company"]++;
        } else if (q.order == Order.CancelAll) {
            rounds[q.firm]++;
            for (uint256 j; j < ids.length; j++) if (books[ids[j]].payee == q.firm) books[ids[j]].over = true;
            did["all ended by a company"]++;
        } else if (q.order == Order.Appoint) {
            appointed[q.firm][record(q.who)] = ++turns[q.firm][record(q.who)];
            did["appointed"]++;
        } else {
            closed[q.firm] = true;
            did["successor named"]++;
        }
    }

    // ---- after every move

    function check(uint256 x) public {
        assertEq(c.balanceOf(address(m)), 0, "the contract holds coins");
        for (uint256 i; i < 3; i++) {
            assertEq(c.balanceOf(readers[i]), bal[readers[i]], "a reader's coins");
            assertEq(c.allowance(readers[i], address(m)), allow[readers[i]], "a reader's permission");
            assertEq(c.balanceOf(payees[i]) + out[i], paid[i], "every coin a reader paid came to the payee");
            assertEq(m.rounds(payees[i]), rounds[i], "rounds");
        }
        for (uint256 i; i < ids.length; i++) plan(ids[i]);
        for (uint256 i; i < all.length; i++) {
            for (uint256 f; f < 2; f++) {
                assertEq(firm[f].seatsOf(all[i]), seats[f][all[i]], "the register: seats");
                (bool active,,) = firm[f].managerOf(all[i]);
                assertEq(active, appointed[f][record(all[i])] != 0, "the register: managers");
            }
        }
        for (uint256 p; p < 3; p++) everybodyComes(p, x);
    }

    function plan(bytes32 id) internal view {
        Plan storage b = books[id];
        (address payer, uint96 amount, address to, uint24 last, uint24 end, uint40 at, uint8 round) = IPlans(address(m)).plans(id);
        assertEq(payer, b.payer);
        assertEq(amount, b.amount);
        assertEq(to, payees[b.payee]);
        assertEq(last, b.last, "the month taken");
        assertEq(at, b.at, "the time of it");
        assertEq(end == 0 || round != rounds[b.payee], b.over, "ended");
        if (end != 0) assertEq(end, b.end, "the last month");
    }

    /// One plan that owes nothing at this moment, and everybody in turn: who is let in to take
    /// (and takes nothing), and that nobody but the reader and the payee's own address ends.
    function everybodyComes(uint256 p, uint256 x) internal {
        bytes32 id;
        for (uint256 i; i < ids.length && id == 0; i++) {
            Plan storage b = books[ids[(x + i) % ids.length]];
            if (b.payee == p && (b.over || b.last == monthNow() || monthNow() > b.end || vm.getBlockTimestamp() < b.at + 21 days)) id = ids[(x + i) % ids.length];
        }
        if (id == 0) return;
        for (uint256 i; i < all.length; i++) {
            address a = all[i];
            vm.prank(a);
            (bool ok,) = address(m).call(abi.encodeCall(m.charge, (one(id))));
            assertEq(ok, mayTake(p, a), "let in to take");
            if (a == payees[p] || (p < 2 && a == address(firm[p]))) continue;
            vm.prank(a);
            (ok,) = address(m).call(abi.encodeCall(m.cancelAll, (payees[p])));
            assertFalse(ok, "ended all");
            if (a == books[id].payer) continue;
            vm.prank(a);
            (ok,) = address(m).call(abi.encodeCall(m.cancel, (one(id))));
            assertFalse(ok, "ended");
        }
    }

    /// One move out of all, by a number, and the count of everything after it.
    function step(uint256 x) external {
        uint256 y = uint256(keccak256(abi.encode(x)));
        uint256 k = y % 100;
        y >>= 8;
        if (k < 18) open(y);
        else if (k < 44) charge(y);
        else if (k < 60) time(y);
        else if (k < 65) purse(y);
        else if (k < 68) leave(y);
        else if (k < 74) move(y);
        else if (k < 77) changeKey(y);
        else if (k < 81) gather(y);
        else if (k < 84) dismiss(y);
        else if (k < 94) propose(y);
        else if (k < 96) resume(y);
        else if (k < 98) object(y);
        else withdraw(y);
        check(y);
    }
}

contract CompanyYearsTest is Test {
    Years internal town;

    function setUp() public {
        town = new Years();
        targetContract(address(town));
        bytes4[] memory s = new bytes4[](1);
        s[0] = town.step.selector;
        targetSelector(FuzzSelector(address(town), s));
    }

    /// Every step counts everything after it; the last word is a count once more.
    /// forge-config: default.invariant.runs = 24
    /// forge-config: default.invariant.depth = 120
    /// forge-config: default.invariant.fail-on-revert = true
    function invariant_only_the_companys_people_take_and_only_into_its_ledger() public {
        town.check(0);
    }

    /// The same from one number after another, until every kind of move has been made.
    function test_the_years_reach_every_kind_of_move() public {
        string[22] memory l = [
            "opened", "not opened", "left", "missed", "refused", "taken by a holder", "taken by a manager",
            "taken by a former key with seats", "taken by a former key of a manager", "taken by a company",
            "taken for a company that named its successor", "ended by a company", "all ended by a company",
            "refused to a company", "not passed", "objected", "seats moved", "keys changed", "gathered",
            "appointed", "dismissed", "paid out"
        ];
        uint256 n;
        uint256 left = 22;
        uint256 fresh = vm.snapshotState();
        vm.pauseGasMetering();
        while (left != 0 && n < 12) {
            for (uint256 i; i < 300; i++) town.step(n * 1000 + i);
            n++;
            for (uint256 i; i < l.length; i++) {
                if (bytes(l[i]).length == 0 || town.did(l[i]) == 0) continue;
                emit log_named_uint(l[i], town.did(l[i]));
                l[i] = "";
                left--;
            }
            vm.revertToState(fresh);
        }
        assertEq(left, 0, "a kind of move that was never made");
    }
}
