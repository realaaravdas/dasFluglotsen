"""Creates /Game/Materials/M_DfModel: vertex-colour base colour + scalar parameters Roughness, Metallic, Emissive.
Used by UDfModelLibrary for the GLB models (aircraft, vehicles, people). Without it the models still render with M_DfVertexColor,
just without per-surface roughness/metal/lamp glow.

STATUS: written without the editor available (cloud session) - untested. Run in the open editor:
  Tools menu -> Execute Python Script... -> pick this file.  Report any error text from the Output Log.
"""
import unreal

ASSET_DIR = "/Game/Materials"
ASSET_NAME = "M_DfModel"


def scalar_param(mel, mat, name, default, x, y):
    p = mel.create_material_expression(mat, unreal.MaterialExpressionScalarParameter, x, y)
    p.set_editor_property("parameter_name", name)
    p.set_editor_property("default_value", default)
    return p


def main():
    path = "%s/%s" % (ASSET_DIR, ASSET_NAME)
    if unreal.EditorAssetLibrary.does_asset_exist(path):
        unreal.log("%s already exists - nothing to do" % path)
        return
    tools = unreal.AssetToolsHelpers.get_asset_tools()
    mat = tools.create_asset(ASSET_NAME, ASSET_DIR, unreal.Material, unreal.MaterialFactoryNew())
    mel = unreal.MaterialEditingLibrary

    vc = mel.create_material_expression(mat, unreal.MaterialExpressionVertexColor, -600, 0)
    mel.connect_material_property(vc, "RGB", unreal.MaterialProperty.MP_BASE_COLOR)

    rough = scalar_param(mel, mat, "Roughness", 0.5, -600, 200)
    mel.connect_material_property(rough, "", unreal.MaterialProperty.MP_ROUGHNESS)
    metal = scalar_param(mel, mat, "Metallic", 0.0, -600, 300)
    mel.connect_material_property(metal, "", unreal.MaterialProperty.MP_METALLIC)

    emis = scalar_param(mel, mat, "Emissive", 0.0, -600, 450)
    mul = mel.create_material_expression(mat, unreal.MaterialExpressionMultiply, -300, 400)
    mel.connect_material_expressions(vc, "RGB", mul, "A")
    mel.connect_material_expressions(emis, "", mul, "B")
    mel.connect_material_property(mul, "", unreal.MaterialProperty.MP_EMISSIVE_COLOR)

    mat.set_editor_property("two_sided", True)   # a wrong winding can never make a part invisible
    mel.recompile_material(mat)
    unreal.EditorAssetLibrary.save_loaded_asset(mat)
    unreal.log("Created %s" % path)


main()
