#!/usr/bin/env python3
"""Measures a session over emulated slow, lossy links (no root needed).

  scripts/check.sh python3 scripts/test-slow-link.py [--seconds 30] [--hardware] [--bin target/debug]
                                                     [--relay] [--bursts]

Each run gets a private network namespace (`unshare -rn`) whose loopback is
shaped with netem: a local directory server, a test-pattern host and a
headless viewer (`slipstream connect`) all talk through it. The host shows
a scrolling page of text (SLIPSTREAM_TEST_BUSY), encoded on the processor
unless --hardware. Prints, per link: seconds to the first picture, frames a
second after it, seconds frozen, the round trip, and whether the session
dropped, and how evenly frames arrived and were shown (the spread of the
gaps between them, and the delay the viewer's playout buffer added;
SLIPSTREAM_NO_SMOOTHING=1 turns the buffer off to compare). Needs
`unshare`, `tc` and `ip` (iproute2); netem shapes both directions on
loopback together.

--relay forces both apps through the server's relay (SLIPSTREAM_RELAY_ONLY)
and shapes only traffic to and from the server's port: the legs that cross
the internet, not the server's own loopback hop to its relay. Each leg gets
the delay, so the round trip is four times it. --bursts scrolls for 2 s and
rests for 2 s, and also reports the frame rate in the first second of each
burst, which shows how fast the stream picks up after a quiet moment.
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

LINKS = [
    ('LAN', ''),
    ('20 Mbit/s, 30 ms', 'delay 15ms rate 20mbit limit 500'),
    ('120 ms', 'delay 60ms 3ms'),
    ('30 ms, uneven (jitter 6 ms)', 'delay 15ms 6ms'),
    ('60 ms, uneven (jitter 10 ms)', 'delay 30ms 10ms'),
    ('2 Mbit/s, 80 ms, 0.5% loss', 'delay 40ms 5ms loss 0.5% rate 2mbit limit 150'),
    ('1 Mbit/s, 200 ms, 2% loss', 'delay 100ms 20ms loss 2% rate 1mbit limit 100'),
    ('600 kbit/s, 250 ms, 1% loss', 'delay 125ms 10ms loss 1% rate 600kbit limit 100'),
]

# Through the relay each leg (host to server, server to viewer) is delayed,
# so a round trip crosses the shaping four times. Rates are shared by both
# legs and both directions.
RELAY_LINKS = [
    ('relay, LAN', ''),
    ('relay, 120 ms', 'delay 30ms 3ms'),
    ('relay, 120 ms, 10 Mbit/s', 'delay 30ms 3ms rate 10mbit limit 400'),
    ('relay, 120 ms, 3 Mbit/s, 0.5% loss', 'delay 30ms 3ms loss 0.5% rate 3mbit limit 200'),
]

PORT = 21217


def shape_loopback(shape, relay):
    """Applies `shape` to loopback: all of it, or (relay) only the server's port."""
    tc = ['tc', 'qdisc', 'add', 'dev', 'lo']
    if not relay:
        subprocess.run([*tc, 'root', 'netem', *shape.split()], check=True)
        return
    # Everything to band 2 (unshaped), the server's port to band 3 (netem).
    subprocess.run([*tc, 'root', 'handle', '1:', 'prio', 'bands', '3', 'priomap', *['1'] * 16], check=True)
    subprocess.run([*tc, 'parent', '1:3', 'handle', '30:', 'netem', *shape.split()], check=True)
    for side in ('dport', 'sport'):
        subprocess.run(['tc', 'filter', 'add', 'dev', 'lo', 'parent', '1:0', 'protocol', 'ip', 'prio', '1', 'u32',
                        'match', 'ip', side, str(PORT), '0xffff', 'flowid', '1:3'], check=True)


def run_inside(bin_dir, seconds, shape, out, relay, bursts):
    """In the namespace: server, host, viewer; shaping starts once the host is online."""
    app, server = str(bin_dir / 'slipstream'), str(bin_dir / 'slipstream-server')
    base = Path(tempfile.mkdtemp(prefix='slip-link-'))
    env = {k: v for k, v in os.environ.items() if k not in ('DISPLAY', 'WAYLAND_DISPLAY')}
    if relay:
        env['SLIPSTREAM_RELAY_ONLY'] = '1'
    subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
    procs = []
    try:
        addr = f'http://127.0.0.1:{PORT}'
        procs.append(subprocess.Popen([server, '--data-dir', str(base / 'server'), '--listen', f'127.0.0.1:{PORT}'],
                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=env))
        for _ in range(100):
            try:
                urllib.request.urlopen(addr + '/', timeout=1)
                break
            except OSError:
                time.sleep(.1)
        for who in ('host', 'viewer'):
            subprocess.run([app, 'set-server', addr], env=env | {'SLIPSTREAM_HOME': str(base / who)},
                           check=True, capture_output=True)
        host_env = env | {'SLIPSTREAM_HOME': str(base / 'host'), 'SLIPSTREAM_TEST_BUSY': 'bursts' if bursts else '1'}
        procs.append(subprocess.Popen([app, 'host', '--test-pattern', '--password', 'slow-link-password'],
                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=host_env))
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
        if relay:
            # Without direct addresses the host is reachable only once it has
            # a home relay and has registered again with it (a few seconds).
            time.sleep(10)
        if shape:
            shape_loopback(shape, relay)
        r = subprocess.run([app, 'connect', '--test-pattern', device, '--password', 'slow-link-password',
                            '--seconds', str(seconds)], env=env | {'SLIPSTREAM_HOME': str(base / 'viewer')},
                           capture_output=True, text=True, timeout=seconds + 120)
        Path(out).write_text(r.stdout)
    finally:
        for p in reversed(procs):
            p.terminate()
            try:
                p.wait(5)
            except subprocess.TimeoutExpired:
                p.kill()


def summary(text):
    rows = re.findall(r'^\s*\d+x\d+\s+([\d.]+) fps\s+(\d+) kbps\s+rtt\s+([\d.]+) ms', text, re.M)
    fps = [float(f) for f, _, _ in rows]
    kbps = [float(k) for _, k, _ in rows]
    rtt = [float(r) for _, _, r in rows]
    first = next((i for i, f in enumerate(fps) if f > 0), None)
    after = fps[first:] if first is not None else []
    # Bursts: seconds whose traffic jumped well above the one before (a
    # burst starting), after the first picture has settled (5 s).
    starts = [fps[i] for i in range(max(first or 0, 5), len(fps)) if kbps[i] > 2.5 * max(kbps[i - 1], 1)]
    # How unevenly frames arrived and were shown (ms), and the delay added.
    pacing = re.findall(r'pacing\s+([\d.]+)>([\d.]+)\s+ms \+([\d.]+)', text)
    half = pacing[len(pacing) // 2:]
    mean = lambda i: sum(float(p[i]) for p in half) / len(half) if half else 0.0
    return {
        'arrived': mean(0), 'shown': mean(1), 'held': mean(2),
        'burst': sum(starts) / len(starts) if starts else None,
        'first': '-' if first is None else f'{first} s',
        'fps': sum(after) / max(len(after), 1),
        'frozen': sum(1 for f in after if f == 0),
        'rtt': sum(rtt) / max(len(rtt), 1),
        'dropped': 'disconnected' in text,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--seconds', type=int, default=30)
    parser.add_argument('--hardware', action='store_true', help='let the host encode on the graphics card')
    parser.add_argument('--bin', type=Path, default=Path(__file__).resolve().parent.parent / 'target/debug')
    parser.add_argument('--relay', action='store_true', help='through the server\'s relay only')
    parser.add_argument('--bursts', action='store_true', help='scroll for 2 s, rest for 2 s')
    parser.add_argument('--keep', type=Path, help='save each run\'s viewer output in this folder')
    parser.add_argument('--only', help='links whose name contains this')
    parser.add_argument('--repeat', type=int, default=1, help='runs of each link')
    parser.add_argument('--inside', nargs=2, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.inside:
        run_inside(args.bin.resolve(), args.seconds, args.inside[0], args.inside[1], args.relay, args.bursts)
        return
    if not args.hardware:
        os.environ['SLIPSTREAM_NO_HWENC'] = '1'
    burst = f' {"burst start":>12}' if args.bursts else ''
    print(f'{"link":36} {"first picture":>14} {"fps":>6}{burst} {"frozen":>7} {"rtt":>8} {"pacing: arrived > shown (held)":>32}')
    links = [(n, shape) for n, shape in (RELAY_LINKS if args.relay else LINKS) if not args.only or args.only in n]
    for name, shape in [link for link in links for _ in range(args.repeat)]:
        with tempfile.NamedTemporaryFile('r', suffix='.txt') as out:
            flags = [*(['--relay'] if args.relay else []), *(['--bursts'] if args.bursts else [])]
            subprocess.run(['unshare', '-rn', sys.executable, __file__, '--seconds', str(args.seconds),
                            '--bin', str(args.bin), *flags, '--inside', shape, out.name], check=True)
            text = Path(out.name).read_text()
            s = summary(text)
        if args.keep:
            args.keep.mkdir(parents=True, exist_ok=True)
            (args.keep / (re.sub(r'[^\w]+', '-', name).strip('-') + '.txt')).write_text(text)
        burst = (f' {s["burst"]:12.1f}' if s['burst'] is not None else f' {"-":>12}') if args.bursts else ''
        print(f'{name:36} {s["first"]:>14} {s["fps"]:6.1f}{burst} {s["frozen"]:5} s {s["rtt"]:6.0f} ms'
              f'   ±{s["arrived"]:4.1f} > ±{s["shown"]:4.1f} ms (+{s["held"]:.1f} ms)'
              + ('  DROPPED' if s['dropped'] else ''), flush=True)


if __name__ == '__main__':
    main()
