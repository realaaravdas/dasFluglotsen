#!/usr/bin/env python3
"""Rewrite only the road/ground vehicle + crew models (leaves aircraft and landmark models untouched)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make_models as MM
import vehicles, workers
for m in vehicles.build_all() + workers.build_all():
    m.write_glb(os.path.join(MM.OUT, m.name + ".glb"))
    print(m.name)
