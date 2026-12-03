// Test-only loopback proxy. The paired App connects on 5166, the fixture Core on 5168.
const http = require('node:http');
let offline = false;
http.createServer((request, response) => {
  if (request.method === 'POST' && ['/fixture/network/online', '/fixture/network/offline'].includes(request.url)) {
    offline = request.url.endsWith('/offline');
    response.writeHead(200, {'Content-Type': 'application/json'});
    response.end('{}');
    return;
  }
  if (offline) { request.socket.destroy(); return; }
  const upstream = http.request({
    hostname: '127.0.0.1', port: 5168, method: request.method, path: request.url, headers: request.headers,
  }, result => {
    response.writeHead(result.statusCode, result.headers);
    result.pipe(response);
  });
  upstream.on('error', () => response.destroy());
  request.pipe(upstream);
}).listen(5166, '127.0.0.1');
