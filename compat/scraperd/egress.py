"""Proxy that is the only way out for scrapers. Refuses private addresses and logs each host."""
import asyncio, ipaddress, socket, sys, urllib.parse

async def resolve(host, port):
    infos = await asyncio.get_running_loop().getaddrinfo(host, port, type=socket.SOCK_STREAM)
    addresses = [i[4][0] for i in infos]
    # Every address must be public, and we connect to the one checked here, so DNS can't switch it.
    if not addresses or not all(ipaddress.ip_address(a).is_global for a in addresses): raise PermissionError('not a public address')
    return sorted(addresses, key=lambda a: ':' in a)

async def pipe(r, w):
    try:
        while d := await r.read(65536): w.write(d); await w.drain()
    except OSError: pass
    finally:
        try: w.write_eof()
        except (OSError, RuntimeError): pass

async def handle(r, w):
    host, up = '?', None
    try:
        head = await asyncio.wait_for(r.readuntil(b'\r\n\r\n'), 30)
        line, rest = head.split(b'\r\n', 1); method, target, version = line.decode('latin1').split(' ')
        if method == 'CONNECT': host, _, port = target.rpartition(':'); host = host.strip('[]'); port = int(port)
        else:
            u = urllib.parse.urlsplit(target); host, port = u.hostname, u.port or 80
            if u.scheme != 'http' or not host: raise ValueError('bad request')
        if port not in (80, 443): raise PermissionError(f'port {port}')
        error = None
        for a in await resolve(host, port):
            try: up = await asyncio.wait_for(asyncio.open_connection(a, port), 15); break
            except (OSError, asyncio.TimeoutError) as e: error = e
        if not up: raise error
        print('ok', host, port, flush=True)
        if method == 'CONNECT': w.write(b'HTTP/1.1 200 OK\r\n\r\n')
        else:
            path = urllib.parse.urlunsplit(('', '', u.path or '/', u.query, ''))
            keep = [h for h in rest.split(b'\r\n') if h and not h.lower().startswith((b'proxy-', b'connection:'))]
            up[1].write(f'{method} {path} {version}\r\n'.encode('latin1') + b'\r\n'.join(keep + [b'Connection: close', b'', b'']))
        await asyncio.gather(pipe(r, up[1]), pipe(up[0], w))
    except Exception as e:
        print('refused' if isinstance(e, PermissionError) else 'failed', host, repr(e)[:120], flush=True)
        try: w.write(b'HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n')
        except OSError: pass
    finally:
        for x in (w, up and up[1]):
            if x: x.close()

async def main():
    s = await asyncio.start_server(handle, '0.0.0.0', 3128, limit=1 << 20)
    async with s: await s.serve_forever()
asyncio.run(main())
