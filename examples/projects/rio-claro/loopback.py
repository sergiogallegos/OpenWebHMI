"""Bind the supplied simulator to a private ephemeral port and report observed requests."""
import struct
import sys
from collections import Counter

import rio_claro_sim as sim

counts = Counter()
answer = sim.answer


def audited(pdu, raw):
    if len(pdu) == 5:
        request = struct.unpack(">BHH", pdu)
        counts[request] += 1
        if counts[request] == 1:
            print("Observed FC, offset, count", request, flush=True)
    return answer(pdu, raw)


sim.answer = audited
with sim.server("W11", int(sys.argv[1])) as server:
    print("Rio listening 127.0.0.1:"+str(server.server_address[1]), flush=True)
    server.serve_forever()
