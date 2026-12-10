#!/usr/bin/env python3
"""Check named station admins, migration and revocation on an isolated PHP site."""
import argparse
import contextlib
import hashlib
import http.cookiejar
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, request, fp, code, message, headers, new_url):
        return None


class Browser:
    def __init__(self, address):
        self.address = address
        self.opener = urllib.request.build_opener(NoRedirect(), urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.csrf = None

    def request(self, path='/admin/?tab=techs', status=200, **form):
        if form:
            form = {'csrf': self.csrf, **form}
        request = urllib.request.Request(self.address + path, data=urllib.parse.urlencode(form, doseq=True).encode() if form else None)
        try:
            response = self.opener.open(request, timeout=10)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            body = response.read().decode()
            assert response.status == status, (response.status, status, body[:160])
        match = re.search(r'name="csrf" value="([a-f0-9]+)"', body)
        if match:
            self.csrf = match.group(1)
        return body

    def login(self, username, password, status=302):
        self.request()
        return self.request(action='login', username=username, password=password, status=status)

    def authorized(self):
        return 'name="action" value="tech_add"' in self.request()

    def save_visibility(self, status=200, **form):
        fields = {'csrf': self.csrf, 'action': 'group_visibility', 'complete': '1', **form}
        request = urllib.request.Request(self.address + '/admin/?tab=groups',
            data=urllib.parse.urlencode(fields, doseq=True).encode(), headers={'Accept': 'application/json'})
        try:
            response = self.opener.open(request, timeout=10)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            assert response.status == status, (response.status, status)
            assert response.headers.get_content_type() == 'application/json'
            result = json.load(response)
            assert result['ok'] == (status == 200)
            return result

    def relay_log(self, action='page', status=200, **query):
        request = urllib.request.Request(self.address + '/admin/?' + urllib.parse.urlencode({'relay_log': action, **query}), headers={'Accept': 'application/json'})
        try:
            response = self.opener.open(request, timeout=10)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            assert response.status == status, (response.status, status)
            if action == 'download' and status == 200:
                assert response.headers.get_content_type() == 'text/plain'
                assert re.fullmatch(r'attachment; filename="slipstream-relay-[0-9-]+\.txt"', response.headers['Content-Disposition'])
                return response.read()
            assert response.headers.get_content_type() == 'application/json'
            assert 'Content-Disposition' not in response.headers
            result = json.load(response)
            assert result['ok'] == (status == 200)
            return result


def verify_relay_history(admin, ordinary, data, web, php):
    """Exercise retained history, cursors, authorization and bounded streaming."""
    path = data / 'relay.log'
    original = path.read_bytes() if path.exists() else None
    try:
        raw = (b'2026-01-01T00:00:00Z INFO relay: EARLIEST-EVENT\n'
               + (b'2026-06-01T00:00:00Z INFO relay: retained event\n' * 6000)
               + '2026-10-29T00:00:00Z WARN relay: LATEST-EVENT café <img data-history-xss>\n'.encode())
        path.write_bytes(raw)
        for browser in [ordinary, Browser(admin.address)]:
            for action in ['page', 'download']:
                browser.relay_log(action, status=401)
        latest = admin.relay_log()['page']
        assert latest['size'] == len(raw) and latest['end'] == len(raw) and latest['start'] > 8192
        result = admin.relay_log(mode='oldest', order='oldest')
        assert 'EARLIEST-EVENT' in result['html'] and result['page']['start'] == 0
        assert 'data-history-xss' not in result['html']
        for direction, page, end in [('older', latest, 0), ('newer', result['page'], len(raw))]:
            for _ in range(20):
                at = page['start'] if direction == 'older' else page['end']
                if at == end:
                    break
                following = admin.relay_log(mode=direction, at=at, source=page['source'])['page']
                assert 0 < following['end'] - following['start'] <= 65536
                assert following['end' if direction == 'older' else 'start'] == at, 'History page skipped bytes'
                page = following
            else:
                raise AssertionError('History navigation did not reach its boundary')
        result = admin.relay_log()
        assert '&lt;img data-history-xss&gt;' in result['html'] and 'café' in result['html']
        for query in [{'mode': 'invalid'}, {'at': -1}, {'at': '999999999999999999999'}, {'mode[]': 'oldest'}, {'source[]': 'a'}, {'order': 'bad'}, {'at[]': '1'}]:
            admin.relay_log(status=400, **query)
        with path.open('ab') as stream:
            stream.write(b'Appended event\n')
        admin.relay_log(mode='older', at=latest['start'], source=latest['source'])
        replacement = path.with_suffix('.replacement')
        replacement.write_bytes(raw)
        replacement.replace(path)
        admin.relay_log(status=409, mode='older', at=latest['start'], source=latest['source'])
        path.write_bytes(b'Shortened log\n')
        admin.relay_log(status=409, mode='older', at=latest['start'], source=admin.relay_log()['page']['source'])
        # An individual line larger than a page, including a split UTF-8 codepoint.
        giant = b'A' * 65535 + 'é'.encode() + b'B' * 70000 + b'\nLAST\n'
        path.write_bytes(giant)
        page = admin.relay_log(mode='oldest')['page']
        assert page['continued'] and page['end'] == 65536
        seen = page['end']
        while seen < len(giant):
            next_page = admin.relay_log(mode='newer', at=seen, source=page['source'])['page']
            assert next_page['start'] == seen and next_page['end'] > seen
            page = next_page
            seen = page['end']
        # ANSI escapes straddling streaming chunk boundaries must not leak.
        colored = b'A' * 65534 + b'\x1b[31mRED\x1b[0m\n' + b'\x00\x07' + 'café\n'.encode()
        path.write_bytes(colored)
        exported = admin.relay_log('download')
        assert hashlib.sha256(exported).digest() == hashlib.sha256(b'A' * 65534 + b'RED\ncaf\xc3\xa9\n').digest()
        path.write_bytes(raw)
        assert hashlib.sha256(admin.relay_log('download')).digest() == hashlib.sha256(raw).digest(), 'Export lost retained history'
        path.unlink()
        admin.relay_log(status=409, mode='older', at=latest['start'], source=latest['source'])
        assert not admin.relay_log()['page']['available']
        path.touch()
        assert admin.relay_log()['page']['size'] == 0
        assert admin.relay_log('download') == b''
        # Stream 24 MiB with an 8 MiB PHP limit, hashing rather than buffering it.
        block = b'2026-01-01T00:00:00Z INFO relay: bounded export\n' * 20000
        expected = hashlib.sha256()
        with path.open('wb') as stream:
            for _ in range(28):
                stream.write(block)
                expected.update(block)
        process = subprocess.Popen([php, '-d', 'memory_limit=8M', '-r',
            'require $argv[1]; slip_relay_log_export();', str(web / 'lib/slipstream.php')], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        actual = hashlib.sha256()
        for chunk in iter(lambda: process.stdout.read(65536), b''):
            actual.update(chunk)
        errors = process.stderr.read(4096)
        assert process.wait(timeout=10) == 0, errors.decode(errors='replace')
        assert actual.digest() == expected.digest(), 'Streaming export was incomplete'
        print('Relay history: full forward/backward paging, auth, validation, rotation/truncation, long/UTF-8 lines, escaped HTML and bounded 24 MiB text export passed', flush=True)
    finally:
        if original is None:
            path.unlink(missing_ok=True)
        else:
            path.write_bytes(original)




def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--browser', action='store_true', help='Also check responsive layouts with Chromium')
    args = parser.parse_args()
    root = Path(__file__).resolve().parent.parent
    php = os.environ.get('SLIPSTREAM_TEST_PHP') or shutil.which('php') or str(Path.home() / '.cache/slipstream-qa-tools/php')
    for source in (root / 'server/station').rglob('*.php'):
        subprocess.run([php, '-l', str(source)], check=True, capture_output=True)
    print('PHP station sources: lint passed', flush=True)
    with tempfile.TemporaryDirectory(prefix='slipstream-admin-test-') as temp:
        base = Path(temp)
        web, data = base / 'web', base / 'data'
        shutil.copytree(root / 'server/station', web)
        (web / 'config.php').write_text('<?php return ["data_dir" => ' + repr(str(data)) + '];\n')

        def cli(code, stdin=None):
            return subprocess.run([php, '-r', 'require $argv[1]; ' + code, str(web / 'lib/slipstream.php')], check=True, capture_output=True, text=True, input=stdin).stdout

        cli("slip_update_save(['checked'=>time()]);")
        with socket.socket() as sock:
            sock.bind(('127.0.0.1', 0))
            port = sock.getsockname()[1]
        address = f'http://127.0.0.1:{port}'
        with (base / 'php.log').open('w') as log:
            server = subprocess.Popen([php, '-S', f'127.0.0.1:{port}', '-t', str(web)], stdout=log, stderr=log)
            try:
                for _ in range(100):
                    try:
                        with socket.create_connection(('127.0.0.1', port), timeout=.1):
                            break
                    except OSError:
                        if server.poll() is not None:
                            raise RuntimeError('PHP fixture failed to start')
                        time.sleep(.05)
                else:
                    raise RuntimeError('PHP fixture startup timed out')
                admin = Browser(address)
                page = admin.request()
                assert 'first administrator account' in page
                admin.request(action='setup', org='Admin fixture', password='original-station-password', password2='original-station-password', status=302)
                account = json.loads((data / 'accounts/admin.json').read_text())
                assert account['admin'] and account['username'] == 'admin'
                assert not json.loads((data / 'station.json').read_text()).get('admin_hash')
                assert admin.authorized(), 'Setup did not establish a named admin session'
                admin.request(action='tech_admin', username='admin', admin='', status=302)
                assert 'Keep at least one' in admin.request()
                admin.request(action='tech_delete', username='admin', status=302)
                assert 'Keep at least one' in admin.request() and admin.authorized()
                admin.request(status=400, csrf='invalid', action='tech_add', username='forbidden', password='forbidden-password')
                assert not (data / 'accounts/forbidden.json').exists()
                admin.request(action='tech_add', username='ordinary', name='Ordinary technician', password='ordinary-password', status=302)
                ordinary = Browser(address)
                assert 'not a station admin' in ordinary.login('ordinary', 'ordinary-password', status=200)
                assert not ordinary.authorized()
                ordinary.request(action='tech_admin', username='ordinary', admin='1')
                assert not json.loads((data / 'accounts/ordinary.json').read_text())['admin'], 'Unauthorized POST changed permissions'
                verify_relay_history(admin, ordinary, data, web, php)
                admin.request(action='station_group_create', group='Done one', status=302)
                admin.request(action='station_group_create', group='Done two', status=302)
                admin.save_visibility(owner='', group='Done one', **{'usernames[]': ['ordinary']})
                admin.save_visibility(owner='', group='Done two', **{'usernames[]': ['admin', 'ordinary']})
                def assignments():
                    return {(a['owner'], a['group']): a['usernames'] for a in json.loads((data / 'shared.json').read_text())['group_assignments']}
                assert assignments()[('', 'Done one')] == ['ordinary']
                assert assignments()[('', 'Done two')] == ['admin', 'ordinary'], 'Saving the second group lost the first'
                before = (data / 'shared.json').read_bytes()
                admin.save_visibility(status=400, csrf='invalid', owner='', group='Done one')
                admin.save_visibility(status=400, complete='', owner='', group='Done one')
                admin.save_visibility(status=400, owner='', group='Done one', **{'usernames[]': ['missing-technician']})
                ordinary.save_visibility(status=401, owner='', group='Done one')
                assert (data / 'shared.json').read_bytes() == before, 'A rejected inline save changed permissions'
                mode = data.stat().st_mode & 0o777
                try:
                    data.chmod(0o500)
                    admin.save_visibility(status=500, owner='', group='Done one')
                finally:
                    data.chmod(mode)
                assert (data / 'shared.json').read_bytes() == before, 'A failed write changed permissions'
                admin.save_visibility(owner='', group='Done one')
                assert ('', 'Done one') not in assignments() and assignments()[('', 'Done two')] == ['admin', 'ordinary']
                print('Station groups: inline saves across rows, clearing, CSRF/auth, input truncation, validation and write-failure preservation passed', flush=True)
                # Themes: LCARS unless the station or the technician says otherwise.
                def theme(browser, path='/admin/'):
                    page = browser.request(path)
                    return re.search(r'<html lang="en" data-theme="([a-z]+)">', page).group(1), 'assets/theme-' in page
                def station_settings(**changes):
                    station = json.loads((data / 'station.json').read_text())
                    fields = {'org': station.get('org', ''), 'motd': station.get('motd', '')}
                    fields.update({k: '1' for k in ('private', 'public_relays', 'approve_links', 'setup_service', 'auto_update') if station.get(k)})
                    admin.request('/admin/?tab=settings', action='settings', status=302, **{**fields, **changes})
                    return json.loads((data / 'station.json').read_text())
                assert theme(admin) == ('lcars', False) and theme(Browser(address), '/') == ('lcars', False)
                assert station_settings(theme='wasteland')['theme'] == 'wasteland'
                assert theme(admin) == ('wasteland', True) and theme(Browser(address), '/') == ('wasteland', True)
                assert 'assets/theme-wasteland.css?v=' in admin.request('/admin/')
                # Apps hear the station's theme in its hello, and follow it by default.
                def hello_theme():
                    key = json.loads((data / 'station.json').read_text()).get('access_key')
                    body = json.dumps({'op': 'hello', 'key': key}).encode()
                    request = urllib.request.Request(address + '/api/', data=body, headers={'Content-Type': 'application/json'})
                    with urllib.request.urlopen(request, timeout=10) as response:
                        return json.load(response)['theme']
                assert hello_theme() == 'wasteland'
                # Windows apps finish setting up (the service) at first start when asked.
                def hello_field(name):
                    key = json.loads((data / 'station.json').read_text()).get('access_key')
                    body = json.dumps({'op': 'hello', 'key': key}).encode()
                    request = urllib.request.Request(address + '/api/', data=body, headers={'Content-Type': 'application/json'})
                    with urllib.request.urlopen(request, timeout=10) as response:
                        return json.load(response)[name]
                assert hello_field('setup_service') is False
                assert station_settings(setup_service='1')['setup_service'] is True and hello_field('setup_service') is True
                assert 'name="setup_service" value="1" checked' in admin.request('/admin/?tab=settings')
                assert station_settings(theme='wasteland')['setup_service'] is True, 'other saves keep it'
                station = json.loads((data / 'station.json').read_text())
                fields = {'org': station.get('org', ''), 'motd': station.get('motd', ''), 'theme': 'wasteland'}
                fields.update({k: '1' for k in ('private', 'public_relays', 'approve_links', 'auto_update') if station.get(k)})
                admin.request('/admin/?tab=settings', action='settings', status=302, **fields)
                assert hello_field('setup_service') is False, 'unticked turns it off'
                # A technician's own choice wins over the station's, for them only.
                admin.request('/admin/?tab=techs', action='my_theme', theme='lcars', status=302)
                assert json.loads((data / 'accounts/admin.json').read_text())['theme'] == 'lcars'
                assert theme(admin) == ('lcars', False) and theme(Browser(address), '/') == ('wasteland', True)
                admin.request('/admin/?tab=techs', action='my_theme', theme='', status=302)
                assert 'theme' not in json.loads((data / 'accounts/admin.json').read_text())
                assert theme(admin) == ('wasteland', True)
                # Unknown names are never stored or put in a page; no change without the form's token.
                admin.request('/admin/?tab=techs', action='my_theme', theme='../evil"', status=302)
                assert 'theme' not in json.loads((data / 'accounts/admin.json').read_text())
                admin.request('/admin/?tab=techs', status=400, csrf='invalid', action='my_theme', theme='lcars')
                assert 'theme' not in json.loads((data / 'accounts/admin.json').read_text())
                assert station_settings(theme='nonsense')['theme'] == 'lcars'
                assert theme(admin) == ('lcars', False) and hello_theme() == 'lcars'
                for name in ('theme-wasteland.css', 'VT323-Regular.woff2'):
                    with urllib.request.urlopen(f'{address}/assets/{name}', timeout=10) as response:
                        assert response.status == 200 and len(response.read()) > 1000
                print('Station themes: station default, technician override and its removal, unknown names, CSRF and theme assets passed', flush=True)
                assert 'Wrong username or password' in Browser(address).login('missing', 'ordinary-password', status=200)
                assert 'Wrong username or password' in Browser(address).login('admin', 'wrong-password', status=200)
                admin.request(action='tech_admin', username='ordinary', admin='1', status=302)
                ordinary.login(' ORDINARY ', 'ordinary-password')
                assert ordinary.authorized(), 'Promoted technician could not use the console'
                admin.request(action='tech_admin', username='ordinary', admin='', status=302)
                ordinary.relay_log(status=401)
                ordinary.relay_log('download', status=401)
                assert not ordinary.authorized(), 'Demotion left an authorized browser session'
                admin.request(action='tech_admin', username='ordinary', admin='1', status=302)
                ordinary.login('ordinary', 'ordinary-password')
                admin.request(action='tech_signout', username='ordinary', status=302)
                assert not ordinary.authorized(), 'Sign out everywhere left an authorized browser session'
                ordinary.login('ordinary', 'ordinary-password')
                admin.request(action='tech_password', username='ordinary', password='replacement-password', status=302)
                assert not ordinary.authorized(), 'Password reset left an authorized browser session'
                ordinary.login('ordinary', 'replacement-password')
                admin.request(action='tech_delete', username='ordinary', status=302)
                ordinary.relay_log(status=401)
                ordinary.relay_log('download', status=401)
                assert not ordinary.authorized(), 'Deleted technician retained web access'
                admin.request(action='logout', status=302)
                assert not admin.authorized()
                admin.login('admin', 'original-station-password')
                print('Station admin: fresh setup, named login, role enforcement, CSRF, last-admin protection, demotion/reset/sign-out/deletion revocation passed', flush=True)
                admin.request(action='tech_add', username='layout-tech', name='Technician with a longer display name', password='layout-tech-password', status=302)
                bulk_ids = json.loads(cli("""
$ids=[];
foreach (['BULK-A','BULK-B','BULK-C'] as $name) {
    $key=bin2hex(sodium_crypto_sign_publickey(sodium_crypto_sign_keypair()));
    $ids[]=slip_store()->register($key,['name'=>$name,'os'=>'Linux','app_version'=>'fixture'],json_encode(['id'=>$key,'addrs'=>[]]));
}
echo json_encode($ids);
"""))
                def shared_groups():
                    return {d['id']: d.get('groups', []) for d in json.loads((data / 'shared.json').read_text())['devices']}
                bulk = lambda status=302, **form: admin.request('/admin/?tab=devices&group=Bulk+one', status=status, action='device_bulk', **form)
                bulk(op='group_add', **{'ids[]': bulk_ids[:2], 'groups[]': ['Bulk one'], 'new_group': 'Bulk two'})
                assert [shared_groups().get(i) for i in bulk_ids] == [['Bulk one', 'Bulk two'], ['Bulk one', 'Bulk two'], None], 'Bulk add to groups failed'
                bulk(op='group_remove', **{'ids[]': bulk_ids, 'groups[]': ['Bulk two']})
                assert [shared_groups().get(i) for i in bulk_ids[:2]] == [['Bulk one'], ['Bulk one']], 'Bulk take out of groups failed'
                bulk(op='assign', **{'ids[]': bulk_ids[:2], 'usernames[]': ['layout-tech']})
                assert {d['id'] for d in json.loads((data / 'accounts/layout-tech.json').read_text())['devices']} >= set(bulk_ids[:2]), 'Bulk assignment failed'
                before = (data / 'shared.json').read_bytes()
                bulk(op='remove')
                bulk(op='remove', **{'ids[]': ['999999999']})
                bulk(op='nonsense', **{'ids[]': bulk_ids})
                bulk(status=400, csrf='invalid', op='remove', **{'ids[]': bulk_ids})
                assert (data / 'shared.json').read_bytes() == before and len(json.loads(cli('echo json_encode(array_column(slip_store()->all(),"id"));'))) == 3, 'A rejected bulk action changed devices'
                bulk(op='remove', **{'ids[]': bulk_ids[:2]})
                assert json.loads(cli('echo json_encode(array_column(slip_store()->all(),"id"));')) == [bulk_ids[2]] and not set(bulk_ids[:2]) & set(shared_groups()), 'Bulk removal failed'
                bulk(op='remove', **{'ids[]': bulk_ids[2:]})
                print('Station devices: bulk groups, assignment and removal, with validation and CSRF, passed', flush=True)
                if args.browser:
                    # A local TCP listener satisfies supervisor health without launching a relay.
                    cli(f"slip_station_save(['relay_port'=>{port}]);")
                    cli("foreach(glob(slip_data_dir().'/rate/*') as $file) unlink($file);")
                    inventory = {
                        'computer_name': 'CUSTOM-PC', 'model': 'Motherboard: ASUS PRIME X870', 'serial_number': '12345670012',
                        'motherboard': 'ASUS PRIME X870', 'motherboard_serial': 'BOARD-123456789',
                        'report': [
                            {'title': 'Computer', 'rows': [['Motherboard', 'ASUS PRIME X870'], ['Motherboard serial', 'BOARD-123456789']]},
                            {'title': 'Network', 'rows': [['IPv4 address', '192.0.2.42']]},
                        ],
                    }
                    device_id = cli("""
$endpoint=bin2hex(sodium_crypto_sign_publickey(sodium_crypto_sign_keypair()));
$id=slip_store()->register($endpoint,['name'=>'CUSTOM-PC','os'=>'Linux','app_version'=>'fixture'],json_encode(['id'=>$endpoint,'addrs'=>[]]));
slip_enroll_device($endpoint,$id,'CUSTOM-PC');
slip_station_group('create','Engineering');
slip_station_group('create','Lab');
slip_user_update('admin',function($a){$a['groups'][]='Admin personal';return $a;});
slip_shared_update(function($devices) use($id) { foreach($devices as &$d) if($d['id']===$id) $d=slip_set_device_groups($d,['Engineering','Lab']); return $devices; });
slip_set_group_assignment('','Engineering',['admin']);
$second=bin2hex(sodium_crypto_sign_publickey(sodium_crypto_sign_keypair()));
$secondId=slip_store()->register($second,['name'=>'SECOND-PC','os'=>'Linux','app_version'=>'fixture'],json_encode(['id'=>$second,'addrs'=>[]]));
slip_enroll_device($second,$secondId,'SECOND-PC');
foreach ([['Bench 10','HARDWARE-BENCH-10',['Zone 10','Zone 2']],['Bench 2','HARDWARE-2\"><img data-device-xss>',['Zone 10']],['UNASSIGNED-PC','UNASSIGNED-PC',[]]] as [$alias,$computer,$groups]) {
    $key=bin2hex(sodium_crypto_sign_publickey(sodium_crypto_sign_keypair()));
    $extraId=slip_store()->register($key,['name'=>$computer,'os'=>$alias==='Bench 2'?'Windows':'Linux','app_version'=>'fixture'],json_encode(['id'=>$key,'addrs'=>[]]));
    slip_enroll_device($key,$extraId,$computer);
    slip_shared_update(function($devices)use($extraId,$alias,$groups){foreach($devices as &$d)if($d['id']===$extraId){$d['name']=$alias;$d=slip_set_device_groups($d,$groups);}return $devices;});
    if ($alias==='Bench 10') slip_store()->unregister($key);
}
slip_inventory_save($endpoint,slip_clean_inventory(json_decode(stream_get_contents(STDIN))));
echo $id;
""", json.dumps(inventory))
                    (data / 'relay.log').write_text(
                        '2026-01-01T00:00:00Z INFO slipstream_relay: EARLIEST-EVENT\n'
                        + '2026-06-01T00:00:00Z INFO slipstream_relay: Retained history event\n' * 4000
                        + '2026-10-29T12:34:56.000Z INFO slipstream_relay: Relay client connected event="relay_client_connected" device_name="CUSTOM-PC" device_id=' + device_id + ' peer="192.0.2.42" endpoint=' + 'a' * 64 + '\n'
                        + '2026-10-29T12:35:56.000Z WARN slipstream_relay: Transport failed event="relay_transport_failed" reason="' + 'long_reason_' * 100 + '"\n'
                        + '2026-10-29T12:36:56.000Z INFO slipstream_relay: Relay client disconnected event="relay_client_disconnected" duration_ms=60000 bytes_from_client=2048 bytes_to_client=4096 device_name="<img data-xss-fixture>"\n')
                    subprocess.run(['node', str(root / 'scripts/test-station-layout.mjs'), address, device_id], check=True)
                # Migrate a legacy station with an existing unrelated "admin" technician.
                cli("slip_station_save(['admin_account'=>null,'admin_hash'=>password_hash('legacy-station-password', PASSWORD_DEFAULT)]); slip_user_update('admin',function($a){$a['admin']=false;return $a;});")
                cli("foreach(glob(slip_data_dir().'/rate/*') as $file) unlink($file);")
                legacy = Browser(address)
                assert 'station-admin' in legacy.request()
                assert not json.loads((data / 'accounts/admin.json').read_text())['admin'], 'Migration elevated a colliding technician'
                assert json.loads((data / 'station.json').read_text())['admin_account'] == 'station-admin'
                assert 'Wrong username or password' in legacy.request(action='login', password='legacy-station-password')
                legacy.login('station-admin', 'legacy-station-password')
                assert legacy.authorized()
                legacy.request(action='tech_admin', username='station-admin', admin='', status=302)
                assert 'Keep at least one' in legacy.request()
                assert json.loads(cli("echo json_encode(password_verify('original-station-password',slip_user_load('admin')['hash']));")), 'Migration replaced the colliding account password'
                print('Station admin: legacy hash migration, username collision, preserved technician password and named legacy sign-in passed', flush=True)
            finally:
                server.terminate()
                with contextlib.suppress(subprocess.TimeoutExpired):
                    server.wait(timeout=5)
                if server.poll() is None:
                    server.kill()
                    server.wait()


if __name__ == '__main__':
    main()
