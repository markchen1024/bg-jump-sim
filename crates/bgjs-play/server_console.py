"""Types lines into the vmangos world server's console, over Docker's own API.

`docker attach` refuses a piped stdin for a container that has a terminal, so this speaks to the
engine's named pipe directly: an attach of stdin alone, then the lines. What the console answers
is read afterwards from the container's log.

usage: python server_console.py <line> [<line>...]     (Windows; Docker Desktop running)
   e.g. python server_console.py "account create NAME password" "account set gmlevel NAME 6"
   then: docker compose logs --tail 20 mangosd
"""
import os
import sys
import time

# The world server's container, as Docker Compose names it in a checkout called vmangos-deploy.
CONTAINER = os.environ.get("BGJS_MANGOSD", "vmangos-deploy-mangosd-1")
pipe = open(r"\\.\pipe\docker_engine", "r+b", buffering=0)
pipe.write(
    (f"POST /containers/{CONTAINER}/attach?stdin=1&stream=1 HTTP/1.1\r\n"
     "Host: docker\r\nUpgrade: tcp\r\nConnection: Upgrade\r\nContent-Length: 0\r\n\r\n").encode()
)
head = b""
while b"\r\n\r\n" not in head:
    head += pipe.read(1)
status = head.split(b"\r\n", 1)[0].decode()
if " 101 " not in status and " 200 " not in status:
    sys.exit(f"attach refused: {status}")
for line in sys.argv[1:]:
    pipe.write(line.encode() + b"\r")
    time.sleep(0.8)
pipe.close()
