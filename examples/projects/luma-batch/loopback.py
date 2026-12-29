"""Own one isolated SQLite training run with ephemeral loopback endpoints."""
import asyncio
import socket
import sys
import uuid

import luma_sim as fixture


async def main():
    with socket.socket() as port:
        port.bind(("127.0.0.1",0))
        fixture.URL = f"opc.tcp://127.0.0.1:{port.getsockname()[1]}/luma/"
    run=fixture.Run("training.sqlite")
    run.dispatch("B11")
    http=fixture.api(run,0)
    print("MES session",uuid.uuid4(),"port",http.server_port,flush=True)
    try:
        await fixture.opc(run,rate=int(sys.argv[1]))
    finally:
        http.shutdown()
        http.server_close()
        run.close()


if __name__=="__main__":
    asyncio.run(main())
