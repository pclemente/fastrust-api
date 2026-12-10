#!/usr/bin/env python3
"""Exercise the compiled bootstrap through the Lambda Runtime HTTP protocol."""
import json
import os
import pathlib
import queue
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

received = queue.Queue()
issued = threading.Event()
done = threading.Event()
event = {
    "version": "2.0", "routeKey": "$default", "rawPath": "/quotes",
    "rawQueryString": "", "headers": {"content-type": "application/json"},
    "requestContext": {"http": {"method": "POST", "path": "/quotes", "protocol": "HTTP/1.1",
                                "sourceIp": "127.0.0.1", "userAgent": "smoke"},
                       "stage": "$default", "requestId": "smoke", "timeEpoch": 0},
    "body": '{"copies":3}', "isBase64Encoded": False,
}


class Runtime(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path != "/2018-06-01/runtime/invocation/next":
            self.send_error(404)
            return
        if issued.is_set():
            done.wait(10)
            return
        issued.set()
        data = json.dumps(event).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Content-Type", "application/json")
        self.send_header("Lambda-Runtime-Aws-Request-Id", "smoke")
        self.send_header("Lambda-Runtime-Deadline-Ms", str(int(time.time() * 1000) + 10000))
        self.send_header("Lambda-Runtime-Invoked-Function-Arn", "arn:aws:lambda:eu-west-1:000000000000:function:starter")
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        data = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        self.send_response(202)
        self.end_headers()
        received.put((self.path, data))


with ThreadingHTTPServer(("127.0.0.1", 0), Runtime) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    env = dict(os.environ, AWS_LAMBDA_RUNTIME_API=f"127.0.0.1:{server.server_port}",
               AWS_LAMBDA_FUNCTION_NAME="starter", AWS_LAMBDA_FUNCTION_VERSION="1",
               AWS_LAMBDA_FUNCTION_MEMORY_SIZE="128", RUST_LOG="warn")
    binary = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "target/debug/bootstrap").resolve()
    child = subprocess.Popen([binary], env=env)
    try:
        path, data = received.get(timeout=10)
        if path != "/2018-06-01/runtime/invocation/smoke/response":
            raise RuntimeError(f"{path}: {data!r}")
        response = json.loads(data)
        assert response["statusCode"] == 200, response
        assert json.loads(response["body"]) == {"total_cents": 1350, "currency": "EUR"}, response
        print("Lambda bootstrap handled an API Gateway v2 invocation: 200, EUR 13.50")
    finally:
        child.terminate()
        done.set()
        child.wait(timeout=10)
        server.shutdown()
