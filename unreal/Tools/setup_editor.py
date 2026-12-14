"""One-time editor setup: creates the vertex-colour material used by the procedural airport geometry.

STATUS: written without the editor available (cloud session) - untested. If it errors, the game still runs
(it falls back to an engine vertex-colour material that is unlit); send me the message from the Output Log.

How to run (inside the open editor):  Tools menu -> Execute Python Script... -> pick this file.
"""
import unreal

ASSET_DIR = "/Game/Materials"
ASSET_NAME = "M_DfVertexColor"


def main():
    path = "%s/%s" % (ASSET_DIR, ASSET_NAME)
    if unreal.EditorAssetLibrary.does_asset_exist(path):
        unreal.log("%s already exists - nothing to do" % path)
        return

    tools = unreal.AssetToolsHelpers.get_asset_tools()
    mat = tools.create_asset(ASSET_NAME, ASSET_DIR, unreal.Material, unreal.MaterialFactoryNew())
    mel = unreal.MaterialEditingLibrary

    vc = mel.create_material_expression(mat, unreal.MaterialExpressionVertexColor, -420, 0)
    mel.connect_material_property(vc, "RGB", unreal.MaterialProperty.MP_BASE_COLOR)

    rough = mel.create_material_expression(mat, unreal.MaterialExpressionConstant, -420, 200)
    rough.set_editor_property("r", 0.88)
    mel.connect_material_property(rough, "", unreal.MaterialProperty.MP_ROUGHNESS)

    # Two-sided so a wrong triangle winding can never make ground or buildings invisible.
    mat.set_editor_property("two_sided", True)

    mel.recompile_material(mat)
    unreal.EditorAssetLibrary.save_loaded_asset(mat)
    unreal.log("Created %s" % path)


main()
