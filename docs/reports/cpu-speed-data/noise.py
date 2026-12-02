"""A background load like a desktop's: bursts of 5 ms of work every 25 ms (a fifth of a core).

usage: python -I noise.py <seconds>
"""
import sys, time

end = time.time() + float(sys.argv[1])
while time.time() < end:
    t = time.perf_counter()
    while time.perf_counter() - t < 0.005:
        pass
    time.sleep(0.02)
