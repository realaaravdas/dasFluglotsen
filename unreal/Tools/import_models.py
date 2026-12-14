"""Imports the authored aircraft/vehicle/people .glb models into /Game/Models.

STATUS: written without access to the editor (cloud session) - untested. If an API name differs in your
engine version, fix it here and tell me.

Run from the repo root on Windows (adjust the engine path):
  "C:\\Program Files\\Epic Games\\UE_5.9\\Engine\\Binaries\\Win64\\UnrealEditor-Cmd.exe" ^
     "<repo>\\unreal\\DasFluglotsen.uproject" -run=pythonscript -script="<repo>\\unreal\\Tools\\import_models.py"
Prerequisite: run Tools/sync_assets first so Content/Raw/models exists.
"""
import os
import unreal

PROJECT_DIR = unreal.SystemLibrary.get_project_directory()
SRC = os.path.join(PROJECT_DIR, "Content", "Raw", "models")
DEST = "/Game/Models"


def main():
    if not os.path.isdir(SRC):
        unreal.log_error("Missing %s - run Tools/sync_assets first" % SRC)
        return
    tasks = []
    for name in sorted(os.listdir(SRC)):
        if not name.lower().endswith(".glb"):
            continue
        t = unreal.AssetImportTask()
        t.filename = os.path.join(SRC, name)
        t.destination_path = DEST
        t.automated = True
        t.replace_existing = True
        t.save = True
        tasks.append(t)
    unreal.AssetToolsHelpers.get_asset_tools().import_asset_tasks(tasks)
    unreal.log("Imported %d models into %s" % (len(tasks), DEST))


main()
