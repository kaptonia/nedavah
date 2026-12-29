// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

/// The coin as far as Monthly meets it: behind a proxy, able to stand still, with a list of
/// addresses it refuses as sender, as receiver and as spender. A transfer succeeds with true or reverts.
contract FiatLogic {
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;
    mapping(address => uint256) public nonces;
    mapping(address => bool) public refused;
    bool public paused;
    event Transfer(address indexed from, address indexed to, uint256 value);
    event Approval(address indexed owner, address indexed spender, uint256 value);

    modifier running() { require(!paused, "Pausable: paused"); _; }
    function pause(bool on) external { paused = on; }
    function refuse(address a, bool on) external { refused[a] = on; }
    function mint(address a, uint256 v) external { balanceOf[a] += v; }
    function burn(address a, uint256 v) external { balanceOf[a] -= v; }
    function approve(address s, uint256 v) external running returns (bool) { _approve(msg.sender, s, v); return true; }
    function digest(address o, address s, uint256 v, uint256 n, uint256 d) public view returns (bytes32) { return keccak256(abi.encode(o, s, v, n, d, address(this), block.chainid)); }
    function permit(address o, address s, uint256 v, uint256 d, uint8 vv, bytes32 r, bytes32 ss) external running {
        require(d == type(uint256).max || d >= block.timestamp, "FiatTokenV2: permit is expired");
        address a = ecrecover(digest(o, s, v, nonces[o]++, d), vv, r, ss);
        require(a != address(0) && a == o, "EIP2612: invalid signature");
        _approve(o, s, v);
    }
    function transferFrom(address f, address t, uint256 v) external running returns (bool) {
        require(!refused[msg.sender] && !refused[f] && !refused[t], "Blacklistable: account is blacklisted");
        require(f != address(0) && t != address(0), "ERC20: transfer from or to the zero address");
        require(v <= balanceOf[f], "ERC20: transfer amount exceeds balance");
        require(v <= allowance[f][msg.sender], "ERC20: transfer amount exceeds allowance");
        balanceOf[f] -= v; balanceOf[t] += v; allowance[f][msg.sender] -= v;
        emit Transfer(f, t, v);
        return true;
    }
    function _approve(address o, address s, uint256 v) private { allowance[o][s] = v; emit Approval(o, s, v); }
}
contract FiatProxy {
    bytes32 private constant SLOT = keccak256("org.zeppelinos.proxy.implementation");
    constructor() { address l = address(new FiatLogic()); bytes32 s = SLOT; assembly { sstore(s, l) } }
    fallback() external {
        bytes32 s = SLOT;
        assembly {
            calldatacopy(0, 0, calldatasize())
            let ok := delegatecall(gas(), sload(s), 0, calldatasize(), 0, 0)
            returndatacopy(0, 0, returndatasize())
            if iszero(ok) { revert(0, returndatasize()) }
            return(0, returndatasize())
        }
    }
}
