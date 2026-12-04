#!/usr/bin/env python3
"""Checks that two devices behind separate routers connect directly (no root needed).

  scripts/check.sh python3 scripts/test-nat-direct.py [--seconds 15] [--bin target/debug] [--delay 15]

Builds a small internet in private network namespaces (`unshare -rn`):

    host ── router A ──┐
                       ├── internet ── station (directory, relay, address discovery)
  viewer ── router B ──┘

Each router translates addresses the way home routers do (nftables
masquerade: replies come back in only from where a packet went out to).
A test-pattern host sits behind one, a headless viewer behind the other.

Runs it twice: with the station's address discovery (the link should move
from the relay to DIRECT within a few seconds) and without (it stays on the
RELAY, as every link between two networks did before 0.40). Prints the
path and round trip for each and fails if either path is wrong. --delay is
the one-way delay of each router's internet link, in ms. The station sits
in the middle of this internet, so relayed and direct round trips are the
same here (four times the delay): the check is the path, not the latency.
Needs `unshare`, `nsenter`, `ip`, `nft`, `tc` and `curl`.
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

STATION = '203.0.113.1'
PORT = 8080


def sh(*cmd, ns=None, **kw):
    cmd = [str(c) for c in cmd]
    if ns:
        cmd = ['nsenter', '-t', str(ns), '-n', *cmd]
    return subprocess.run(cmd, check=True, **kw)


def new_namespace(procs):
    p = subprocess.Popen(['unshare', '-n', 'sleep', '3600'])
    procs.append(p)
    for _ in range(50):
        if os.path.exists(f'/proc/{p.pid}/ns/net') and os.readlink(f'/proc/{p.pid}/ns/net') != os.readlink('/proc/self/ns/net'):
            break
        time.sleep(.05)
    sh('ip', 'link', 'set', 'lo', 'up', ns=p.pid)
    return p.pid


def network(procs, n, delay):
    """A router on the internet (198.51.100.x) with one device behind it (192.168.n.2)."""
    router, device = new_namespace(procs), new_namespace(procs)
    wan, net = f'198.51.100.{n * 4 + 2}', f'198.51.100.{n * 4 + 1}'
    sh('ip', 'link', 'add', f'net{n}', 'type', 'veth', 'peer', 'name', 'wan', 'netns', router)
    sh('ip', 'addr', 'add', f'{net}/30', 'dev', f'net{n}')
    sh('ip', 'link', 'set', f'net{n}', 'up')
    sh('ip', 'addr', 'add', f'{wan}/30', 'dev', 'wan', ns=router)
    sh('ip', 'link', 'set', 'wan', 'up', ns=router)
    sh('ip', 'route', 'add', 'default', 'via', net, ns=router)
    sh('ip', 'link', 'add', 'lan', 'type', 'veth', 'peer', 'name', 'eth0', 'netns', device, ns=router)
    sh('ip', 'addr', 'add', f'192.168.{n}.1/24', 'dev', 'lan', ns=router)
    sh('ip', 'link', 'set', 'lan', 'up', ns=router)
    sh('ip', 'addr', 'add', f'192.168.{n}.2/24', 'dev', 'eth0', ns=device)
    sh('ip', 'link', 'set', 'eth0', 'up', ns=device)
    sh('ip', 'route', 'add', 'default', 'via', f'192.168.{n}.1', ns=device)
    sh('sysctl', '-qw', 'net.ipv4.ip_forward=1', ns=router)
    rules = """
table ip nat {
  chain masq {
    type nat hook postrouting priority 100;
    oifname "wan" masquerade
  }
}
table ip filter {
  chain forwarded {
    type filter hook forward priority 0; policy drop;
    ct state established,related accept
    iifname "lan" accept
  }
  chain incoming {
    type filter hook input priority 0; policy drop;
    ct state established,related accept
    iifname "lan" accept
    iifname "lo" accept
  }
}
"""
    sh('nft', '-f', '-', ns=router, input=rules, text=True)
    if delay:
        sh('tc', 'qdisc', 'add', 'dev', 'wan', 'root', 'netem', 'delay', f'{delay}ms', ns=router)
        sh('tc', 'qdisc', 'add', 'dev', f'net{n}', 'root', 'netem', 'delay', f'{delay}ms')
    return device


def run_inside(bin_dir, seconds, delay, discovery, out):
    app, server = str(bin_dir / 'slipstream'), str(bin_dir / 'slipstream-server')
    base = Path(tempfile.mkdtemp(prefix='slip-nat-'))
    env = {k: v for k, v in os.environ.items() if k not in ('DISPLAY', 'WAYLAND_DISPLAY')}
    env['SLIPSTREAM_NO_HWENC'] = '1'
    procs = []
    try:
        sh('ip', 'link', 'set', 'lo', 'up')
        sh('ip', 'link', 'add', 'dummy0', 'type', 'dummy')
        sh('ip', 'addr', 'add', f'{STATION}/32', 'dev', 'dummy0')
        sh('ip', 'link', 'set', 'dummy0', 'up')
        sh('sysctl', '-qw', 'net.ipv4.ip_forward=1')
        host_ns, viewer_ns = network(procs, 1, delay), network(procs, 2, delay)
        addr = f'http://{STATION}:{PORT}'
        log = (base / 'server.log').open('w')
        procs.append(subprocess.Popen(
            [server, '--data-dir', str(base / 'server'), '--listen', f'{STATION}:{PORT}', '--public-url', addr,
             *([] if discovery else ['--no-discovery'])], stdout=log, stderr=log, env=env))
        for _ in range(100):
            if subprocess.run(['nsenter', '-t', str(host_ns), '-n', 'curl', '-s', '-m', '1', '-o', '/dev/null', addr + '/']).returncode == 0:
                break
            time.sleep(.1)
        else:
            raise SystemExit('the station was never reachable from behind the router')
        for who in ('host', 'viewer'):
            subprocess.run([app, 'set-server', addr], env=env | {'SLIPSTREAM_HOME': str(base / who)},
                           check=True, capture_output=True)
        host_env = env | {'SLIPSTREAM_HOME': str(base / 'host'), 'RUST_LOG': 'info'}
        host_log = (base / 'host.log').open('w')
        procs.append(subprocess.Popen(['nsenter', '-t', str(host_ns), '-n', app, 'host', '--test-pattern',
                                       '--password', 'nat-test-password'], stdout=host_log, stderr=host_log, env=host_env))
        device = None
        for _ in range(200):
            info = subprocess.run([app, 'info'], env=host_env, capture_output=True, text=True).stdout
            m = re.search(r'device id\s*:\s*([0-9 ]{9,11})', info)
            if m and m.group(1).strip():
                device = m.group(1).replace(' ', '')
                break
            time.sleep(.2)
        if not device:
            raise SystemExit('the host never registered')
        # The host registers again with its relay and discovered address.
        time.sleep(12)
        r = subprocess.run(['nsenter', '-t', str(viewer_ns), '-n', app, 'connect', '--test-pattern', device,
                            '--password', 'nat-test-password', '--seconds', str(seconds)],
                           env=env | {'SLIPSTREAM_HOME': str(base / 'viewer')}, capture_output=True, text=True,
                           timeout=seconds + 120)
        Path(out).write_text(r.stdout + '\n--- viewer stderr ---\n' + r.stderr[-3000:] + '\n--- host log ---\n'
                             + (base / 'host.log').read_text()[-3000:] + '\n--- server log ---\n'
                             + (base / 'server.log').read_text()[-3000:])
    finally:
        for p in reversed(procs):
            p.terminate()
            try:
                p.wait(5)
            except subprocess.TimeoutExpired:
                p.kill()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--seconds', type=int, default=15)
    parser.add_argument('--delay', type=int, default=15, help='one-way delay of each router\'s internet link, ms')
    parser.add_argument('--bin', type=Path, default=Path(__file__).resolve().parent.parent / 'target/debug')
    parser.add_argument('--keep', type=Path, help='save each run\'s output and logs in this folder')
    parser.add_argument('--inside', nargs=2, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.inside:
        run_inside(args.bin.resolve(), args.seconds, args.delay, args.inside[0] == 'on', args.inside[1])
        return
    failed = False
    print(f'{"address discovery":18} {"path at the end":>16} {"direct after":>13} {"fps":>6} {"round trip":>11}')
    for discovery in ('on', 'off'):
        with tempfile.NamedTemporaryFile('r', suffix='.txt') as out:
            subprocess.run(['unshare', '-rn', sys.executable, __file__, '--seconds', str(args.seconds), '--delay',
                            str(args.delay), '--bin', str(args.bin), '--inside', discovery, out.name], check=True)
            text = Path(out.name).read_text()
        if args.keep:
            args.keep.mkdir(parents=True, exist_ok=True)
            (args.keep / f'discovery-{discovery}.txt').write_text(text)
        rows = re.findall(r'^\s*\d+x\d+\s+([\d.]+) fps\s+\d+ kbps\s+rtt\s+([\d.]+) ms.*?\b(RELAY|DIRECT)', text, re.M)
        if not rows:
            print(f'{discovery:18} no session')
            failed = True
            continue
        paths = [p for _, _, p in rows]
        first = paths.index('DIRECT') if 'DIRECT' in paths else None
        tail = rows[len(rows) // 2:]
        fps = sum(float(f) for f, _, _ in tail) / len(tail)
        rtt = sum(float(r) for _, r, _ in tail) / len(tail)
        want = 'DIRECT' if discovery == 'on' else 'RELAY'
        ok = paths[-1] == want
        failed |= not ok
        print(f'{discovery:18} {paths[-1]:>16} {"-" if first is None else f"{first} s":>13} {fps:6.1f} {rtt:8.0f} ms'
              + ('' if ok else f'   EXPECTED {want}'), flush=True)
    sys.exit(1 if failed else 0)


if __name__ == '__main__':
    main()
