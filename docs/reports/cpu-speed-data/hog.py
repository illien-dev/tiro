"""Keeps N processes busy for S seconds: another program that takes every CPU.
usage: python -I hog.py <processes> <seconds>"""
import multiprocessing, sys, time


def spin(until):
    x = 0
    while time.time() < until:
        x += 1


if __name__ == "__main__":
    n, s = int(sys.argv[1]), float(sys.argv[2])
    until = time.time() + s
    ps = [multiprocessing.Process(target=spin, args=(until,)) for _ in range(n)]
    for p in ps:
        p.start()
    for p in ps:
        p.join()
