"""Prints the days on which the ridge is worth it."""
import csv
import sys

LIMIT = 60  # km/h


def good(day):
    return int(day["wind"]) < LIMIT and float(day["rain"]) < 2.5


with open(sys.argv[1], newline="") as f:
    for day in csv.DictReader(f):
        if good(day):
            print(day["day"], "go")
