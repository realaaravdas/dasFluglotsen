"""Creates the dasFluglotsen "look" assets: PBR master materials, instances, a material parameter collection, textures.

STATUS: written without the editor (cloud session) - UNTESTED. Every asset is built in its own try/except; a failure logs a
traceback and leaves the rest intact (ground/building fall back to a plain vertex-colour material). Safe to re-run: existing
assets are rebuilt in place. Run once after the first successful C++ build:
    Tools menu -> Execute Python Script... -> unreal/Tools/look_materials.py
Then READ THE OUTPUT LOG (filter "DfLook"): material compile errors (HLSL) show up there as "[SM6] ... error".

All shading maths lives in plain text files unreal/Content/Look/hlsl/*.hlsl (Custom-node bodies). The header lines
`// @in <Name> <type> <source>` of each file describe the node inputs, so tuning a shader = edit the .hlsl and re-run.

Creates (under /Game/Look):  MPC_DfLook, T_Df_* textures, M_DfGround, M_DfBuilding, M_DfWater, M_DfGlass, M_DfAircraftPaint,
M_DfStars, M_DfRain, M_DfSnow, PP_DfCctv (post-process), MI_* instances.
"""
import os
import re
import traceback

import unreal

mel = unreal.MaterialEditingLibrary
eal = unreal.EditorAssetLibrary
tools = unreal.AssetToolsHelpers.get_asset_tools()

LOOK_DIR = "/Game/Look"
TEX_DIR = "/Game/Look/Textures"
PROJECT = unreal.SystemLibrary.get_project_directory()
HLSL_DIR = os.path.join(PROJECT, "Content", "Look", "hlsl")
RAW_TEX = os.path.join(PROJECT, "Content", "Raw", "textures")
RAW_GLOBE = os.path.join(PROJECT, "Content", "Raw", "globe")
WHITE_TEX = "/Engine/EngineResources/WhiteSquareTexture"

# Must match the names used by Source/DasFluglotsen/Look/DfLookComponent.cpp
MPC_SCALARS = [("Wetness", 0.0), ("RainIntensity", 0.0), ("SnowIntensity", 0.0), ("SnowCover", 0.0), ("WaterChop", 0.3),
               ("NightFactor", 0.0), ("Overcast", 0.0), ("AuroraStrength", 0.0), ("BuildingLit", 0.0), ("Shelter", 0.0),
               ("WindX", 0.0), ("WindY", 0.0), ("WindDir", 280.0), ("AmbientLuma", 1.0), ("LightningFlash", 0.0)]

CREATED, FAILED = [], []
STATE = {"mpc": None, "have_tex": True, "tex": {}}


def log(msg):
    unreal.log("[DfLook] " + msg)


def warn(msg):
    unreal.log_warning("[DfLook] " + msg)


def cls(*names):
    for n in names:
        c = getattr(unreal, n, None)
        if c is not None:
            return c
    raise RuntimeError("none of these unreal classes exist: %s" % (names,))


def enum_val(enum_name, *members):
    en = getattr(unreal, enum_name)
    for m in members:
        if hasattr(en, m):
            return getattr(en, m)
    raise RuntimeError("enum %s has none of %s" % (enum_name, members))


def set_prop(obj, name, value):
    try:
        obj.set_editor_property(name, value)
        return True
    except Exception as e:  # noqa
        warn("cannot set %s on %s: %s" % (name, obj.get_name() if hasattr(obj, "get_name") else obj, e))
        return False


# ------------------------------------------------------------------------------------------------ textures
def import_textures():
    result = {}
    wanted = []
    for n in ("L0", "L1", "L2", "L9"):
        wanted += [(n + "_albedo", True), (n + "_pbr", False)]
    if not os.path.isdir(RAW_TEX):
        warn("no %s - run Tools/sync_assets first; ground/buildings use procedural colour only (TexAmt=0)" % RAW_TEX)
        STATE["have_tex"] = False
        return result
    eal.make_directory(TEX_DIR)
    for key, srgb in wanted:
        path = "%s/T_Df_%s" % (TEX_DIR, key)
        try:
            if not eal.does_asset_exist(path):
                fn = os.path.join(RAW_TEX, key + ".png")
                if not os.path.isfile(fn):
                    STATE["have_tex"] = False
                    warn("missing " + fn)
                    continue
                t = unreal.AssetImportTask()
                t.set_editor_property("filename", fn)
                t.set_editor_property("destination_path", TEX_DIR)
                t.set_editor_property("destination_name", "T_Df_" + key)
                t.set_editor_property("automated", True)
                t.set_editor_property("replace_existing", True)
                t.set_editor_property("save", True)
                tools.import_asset_tasks([t])
            tex = eal.load_asset(path)
            if tex is None:
                STATE["have_tex"] = False
                continue
            set_prop(tex, "srgb", srgb)
            set_prop(tex, "compression_settings", unreal.TextureCompressionSettings.TC_DEFAULT)
            if srgb:
                set_prop(tex, "compress_without_alpha", True)
            eal.save_loaded_asset(tex)
            result[key] = tex
        except Exception:
            STATE["have_tex"] = False
            warn("texture %s failed:\n%s" % (key, traceback.format_exc()))
    # globe textures (for the UI package); optional
    if os.path.isdir(RAW_GLOBE):
        for fn in sorted(os.listdir(RAW_GLOBE)):
            base, ext = os.path.splitext(fn)
            if ext.lower() not in (".png", ".jpg"):
                continue
            path = "%s/Globe/T_Df_Globe_%s" % (LOOK_DIR, base)
            try:
                if not eal.does_asset_exist(path):
                    t = unreal.AssetImportTask()
                    t.set_editor_property("filename", os.path.join(RAW_GLOBE, fn))
                    t.set_editor_property("destination_path", LOOK_DIR + "/Globe")
                    t.set_editor_property("destination_name", "T_Df_Globe_" + base)
                    t.set_editor_property("automated", True)
                    t.set_editor_property("replace_existing", True)
                    t.set_editor_property("save", True)
                    tools.import_asset_tasks([t])
            except Exception:
                warn("globe texture %s failed:\n%s" % (fn, traceback.format_exc()))
    return result


# ------------------------------------------------------------------------------------------------ MPC
def make_mpc():
    path = LOOK_DIR + "/MPC_DfLook"
    try:
        if eal.does_asset_exist(path):
            mpc = eal.load_asset(path)
        else:
            mpc = tools.create_asset("MPC_DfLook", LOOK_DIR, unreal.MaterialParameterCollection,
                                     unreal.MaterialParameterCollectionFactoryNew())
        params = []
        for name, default in MPC_SCALARS:
            p = unreal.CollectionScalarParameter()
            p.set_editor_property("parameter_name", name)
            p.set_editor_property("default_value", default)
            params.append(p)
        mpc.set_editor_property("scalar_parameters", params)
        eal.save_loaded_asset(mpc)
        STATE["mpc"] = mpc
        CREATED.append(path)
        log("created " + path)
    except Exception:
        FAILED.append(path)
        warn("MPC failed (materials fall back to plain scalar parameters; weather will not drive them):\n" + traceback.format_exc())


# ------------------------------------------------------------------------------------------------ graph helpers
def get_or_create_material(name):
    path = "%s/%s" % (LOOK_DIR, name)
    if eal.does_asset_exist(path):
        mat = eal.load_asset(path)
        try:
            mel.delete_all_material_expressions(mat)
        except Exception:
            eal.delete_asset(path)
            mat = tools.create_asset(name, LOOK_DIR, unreal.Material, unreal.MaterialFactoryNew())
    else:
        mat = tools.create_asset(name, LOOK_DIR, unreal.Material, unreal.MaterialFactoryNew())
    return mat


def new(mat, cname, x=0, y=0):
    names = cname if isinstance(cname, (list, tuple)) else [cname]
    return mel.create_material_expression(mat, cls(*names), x, y)


def link(a, aout, b, *binputs):
    for name in binputs:
        if mel.connect_material_expressions(a, aout, b, name):
            return
    raise RuntimeError("cannot connect %s.%s -> %s.%s" % (a.get_name(), aout, b.get_name(), binputs))


def prop(*names):
    return enum_val("MaterialProperty", *names)


def tex_asset(key):
    t = STATE["tex"].get(key)
    if t is None:
        return eal.load_asset(WHITE_TEX)
    return t


class Ctx:
    """Caches shared source nodes (WorldPosition, params, ...) of one material."""

    def __init__(self, mat):
        self.mat = mat
        self.cache = {}
        self.x = -1400
        self.y = 0

    def pos(self):
        self.y += 180
        return self.x, self.y


def src_node(ctx, name, typ, source):
    """Returns (expression, output_name) for one @in spec."""
    mat = ctx.mat
    key = source if source in ("wp", "vcolor", "vnormal", "campos", "camvec", "time", "uv") else "%s:%s" % (source.split(":")[0], name)
    if key in ctx.cache:
        return ctx.cache[key], ""
    x, y = ctx.pos()
    kind, _, arg = source.partition(":")
    if kind == "wp":
        e = new(mat, "MaterialExpressionWorldPosition", x, y)
    elif kind == "vcolor":
        e = new(mat, "MaterialExpressionVertexColor", x, y)
    elif kind == "vnormal":
        e = new(mat, "MaterialExpressionVertexNormalWS", x, y)
    elif kind == "campos":
        e = new(mat, "MaterialExpressionCameraPositionWS", x, y)
    elif kind == "camvec":
        e = new(mat, ["MaterialExpressionCameraVectorWS", "MaterialExpressionCameraVector"], x, y)
    elif kind == "time":
        e = new(mat, "MaterialExpressionTime", x, y)
    elif kind == "uv":
        e = new(mat, "MaterialExpressionTextureCoordinate", x, y)
    elif kind == "param":
        e = new(mat, "MaterialExpressionScalarParameter", x, y)
        e.set_editor_property("parameter_name", name)
        default = float(arg)
        if name == "TexAmt" and not STATE["have_tex"]:
            default = 0.0
        e.set_editor_property("default_value", default)
        set_prop(e, "group", "DfLook")
    elif kind == "mpc":
        if STATE["mpc"] is not None:
            e = new(mat, "MaterialExpressionCollectionParameter", x, y)
            e.set_editor_property("collection", STATE["mpc"])
            e.set_editor_property("parameter_name", arg)
        else:
            e = new(mat, "MaterialExpressionScalarParameter", x, y)
            e.set_editor_property("parameter_name", arg)
            e.set_editor_property("default_value", dict(MPC_SCALARS).get(arg, 0.0))
    elif kind in ("vec", "vec2"):
        vals = [float(v) for v in arg.split(",")]
        while len(vals) < 4:
            vals.append(0.0 if len(vals) < 3 else 1.0)
        e = new(mat, "MaterialExpressionVectorParameter", x, y)
        e.set_editor_property("parameter_name", name)
        e.set_editor_property("default_value", unreal.LinearColor(vals[0], vals[1], vals[2], vals[3]))
        set_prop(e, "group", "DfLook")
    elif kind == "tex":
        e = new(mat, ["MaterialExpressionTextureObjectParameter"], x, y)
        e.set_editor_property("parameter_name", name)
        t = tex_asset(arg)
        e.set_editor_property("texture", t)
        try:
            srgb = t.get_editor_property("srgb")
            e.set_editor_property("sampler_type", enum_val("MaterialSamplerType", "SAMPLERTYPE_COLOR" if srgb else "SAMPLERTYPE_LINEAR_COLOR"))
        except Exception:
            pass
        set_prop(e, "group", "DfLook")
    else:
        raise RuntimeError("source %r of input %s must be bound by the caller" % (source, name))
    ctx.cache[key] = e
    return e, ""


def parse_hlsl(fname):
    with open(os.path.join(HLSL_DIR, fname), "r") as f:
        text = f.read()
    spec = {"out": "float4", "extras": [], "inputs": [], "body": []}
    for line in text.splitlines():
        m = re.match(r"^//\s*@(\w+)\s+(.*)$", line)
        if not m:
            spec["body"].append(line)
            continue
        tag, rest = m.group(1), m.group(2).split()
        if tag == "out":
            spec["out"] = rest[0]
        elif tag == "extra":
            spec["extras"].append((rest[0], rest[1]))
        elif tag == "in":
            spec["inputs"].append((rest[0], rest[1], rest[2] if len(rest) > 2 else "param:0"))
    spec["body"] = "\n".join(spec["body"])
    return spec


def _otype(t):
    return enum_val("CustomMaterialOutputType", {"float": "CMOT_FLOAT1", "float2": "CMOT_FLOAT2", "float3": "CMOT_FLOAT3", "float4": "CMOT_FLOAT4"}[t])


COMMON_CACHE = []


def common_hlsl():
    if not COMMON_CACHE:
        with open(os.path.join(HLSL_DIR, "common.hlsl"), "r") as f:
            COMMON_CACHE.append(f.read())
    return COMMON_CACHE[0]


def custom(ctx, fname, bindings=None, x=0, y=0, label=None):
    """Builds a Custom node from hlsl/<fname>. bindings: {InputName: (expr, out_name)} for caller-supplied inputs."""
    bindings = bindings or {}
    spec = parse_hlsl(fname)
    mat = ctx.mat
    node = mel.create_material_expression(mat, unreal.MaterialExpressionCustom, x, y)
    code = common_hlsl() + spec["body"] + "\n#undef DF_S\n#undef DF_H21\n#undef DF_H22\n#undef DF_VN\n#undef DF_FBM3\n#undef DF_LUM\n"
    node.set_editor_property("code", code)
    node.set_editor_property("description", label or fname.replace(".hlsl", ""))
    node.set_editor_property("output_type", _otype(spec["out"]))
    ins = []
    for name, _t, _s in spec["inputs"]:
        ci = unreal.CustomInput()
        ci.set_editor_property("input_name", name)
        ins.append(ci)
    node.set_editor_property("inputs", ins)
    if spec["extras"]:
        outs = []
        for name, t in spec["extras"]:
            co = unreal.CustomOutput()
            co.set_editor_property("output_name", name)
            co.set_editor_property("output_type", _otype(t))
            outs.append(co)
        node.set_editor_property("additional_outputs", outs)
    for name, typ, source in spec["inputs"]:
        if name in bindings:
            e, o = bindings[name]
        else:
            e, o = src_node(ctx, name, typ, source)
        mel.connect_material_expressions(e, o, node, name) or warn("%s: could not connect input %s" % (fname, name))
    return node, spec


def pbr_outputs(ctx, node, extras_map, base=True, rough=True):
    """Main output = float4(BaseColor.rgb, Roughness.a) -> pins; extras by output name."""
    mat = ctx.mat
    if base:
        m = new(mat, "MaterialExpressionComponentMask", 200, 0)
        for c, v in (("r", True), ("g", True), ("b", True), ("a", False)):
            m.set_editor_property(c, v)
        link(node, "", m, "Input")
        mel.connect_material_property(m, "", prop("MP_BASE_COLOR"))
    if rough:
        m = new(mat, "MaterialExpressionComponentMask", 200, 200)
        for c, v in (("r", False), ("g", False), ("b", False), ("a", True)):
            m.set_editor_property(c, v)
        link(node, "", m, "Input")
        mel.connect_material_property(m, "", prop("MP_ROUGHNESS"))
    for out_name, prop_names in extras_map.items():
        try:
            if not mel.connect_material_property(node, out_name, prop(*prop_names)):
                warn("%s: extra output %s not connected (additional outputs unsupported?)" % (mat.get_name(), out_name))
        except Exception as e:
            warn("%s: extra output %s failed: %s" % (mat.get_name(), out_name, e))


def finish(mat):
    mel.recompile_material(mat)
    eal.save_loaded_asset(mat)


def fallback_vertex_color(mat):
    mel.delete_all_material_expressions(mat)
    vc = new(mat, "MaterialExpressionVertexColor", -400, 0)
    mel.connect_material_property(vc, "", prop("MP_BASE_COLOR"))
    r = new(mat, "MaterialExpressionConstant", -400, 200)
    r.set_editor_property("r", 0.85)
    mel.connect_material_property(r, "", prop("MP_ROUGHNESS"))
    set_prop(mat, "two_sided", True)
    finish(mat)
    warn("%s: built the plain vertex-colour FALLBACK" % mat.get_name())


def build(name, fn, fallback=False):
    path = "%s/%s" % (LOOK_DIR, name)
    try:
        mat = get_or_create_material(name)
        ctx = Ctx(mat)
        fn(mat, ctx)
        finish(mat)
        CREATED.append(path)
        log("created " + path)
        return mat
    except Exception:
        FAILED.append(path)
        warn("%s FAILED:\n%s" % (name, traceback.format_exc()))
        if fallback:
            try:
                fallback_vertex_color(get_or_create_material(name))
            except Exception:
                warn("fallback failed too:\n" + traceback.format_exc())
        return None


# ------------------------------------------------------------------------------------------------ materials
EXTRAS_PBR = {"Normal": ("MP_NORMAL",), "Metallic": ("MP_METALLIC",), "Emissive": ("MP_EMISSIVE_COLOR",), "Spec": ("MP_SPECULAR",),
              "Opacity": ("MP_OPACITY",), "ClearCoat": ("MP_CUSTOM_DATA0", "MP_CUSTOMDATA0"), "ClearCoatRough": ("MP_CUSTOM_DATA1", "MP_CUSTOMDATA1")}


def m_ground(mat, ctx):
    set_prop(mat, "two_sided", True)
    node, spec = custom(ctx, "ground.hlsl", x=-400, y=0)
    pbr_outputs(ctx, node, {k: v for k, v in EXTRAS_PBR.items() if k in ("Normal", "Metallic")})


def m_building(mat, ctx):
    set_prop(mat, "two_sided", True)
    node, spec = custom(ctx, "building.hlsl", x=-400, y=0)
    pbr_outputs(ctx, node, {k: v for k, v in EXTRAS_PBR.items() if k in ("Normal", "Metallic", "Emissive", "Spec")})


def m_water(mat, ctx):
    node, spec = custom(ctx, "water.hlsl", x=-400, y=0)
    try:
        # Preferred: engine single-layer water shading (needs "Single Layer Water" enabled in Project Settings > Rendering)
        mat.set_editor_property("shading_model", enum_val("MaterialShadingModel", "MSM_SINGLE_LAYER_WATER"))
        out = new(mat, "MaterialExpressionSingleLayerWaterMaterialOutput", 300, 400)
        for pin, vals in (("ScatteringCoefficients", (0.0022, 0.0040, 0.0035)), ("AbsorptionCoefficients", (0.0090, 0.0035, 0.0045))):
            v = new(mat, "MaterialExpressionConstant3Vector", 100, 400 if pin.startswith("S") else 550)
            v.set_editor_property("constant", unreal.LinearColor(vals[0], vals[1], vals[2], 1.0))
            link(v, "", out, pin)
        black = new(mat, "MaterialExpressionConstant3Vector", 100, 0)
        black.set_editor_property("constant", unreal.LinearColor(0.0, 0.0, 0.0, 1.0))
        mel.connect_material_property(black, "", prop("MP_BASE_COLOR"))
        m = new(mat, "MaterialExpressionComponentMask", 200, 200)
        for c, v in (("r", False), ("g", False), ("b", False), ("a", True)):
            m.set_editor_property(c, v)
        link(node, "", m, "Input")
        mel.connect_material_property(m, "", prop("MP_ROUGHNESS"))
        mel.connect_material_property(node, "Normal", prop("MP_NORMAL"))
        log("M_DfWater: single-layer-water variant")
    except Exception:
        warn("single-layer-water variant failed, building the translucent fallback:\n" + traceback.format_exc())
        mel.delete_all_material_expressions(mat)
        ctx.cache.clear()
        mat.set_editor_property("shading_model", enum_val("MaterialShadingModel", "MSM_DEFAULT_LIT"))
        mat.set_editor_property("blend_mode", enum_val("BlendMode", "BLEND_TRANSLUCENT"))
        set_prop(mat, "translucency_lighting_mode", enum_val("TranslucencyLightingMode", "TLM_SURFACE_PER_PIXEL_LIGHTING"))
        node, spec = custom(ctx, "water.hlsl", x=-400, y=0)
        pbr_outputs(ctx, node, {"Normal": ("MP_NORMAL",), "Opacity": ("MP_OPACITY",)})
    set_prop(mat, "two_sided", True)


def m_glass(mat, ctx):
    mat.set_editor_property("blend_mode", enum_val("BlendMode", "BLEND_TRANSLUCENT"))
    set_prop(mat, "translucency_lighting_mode", enum_val("TranslucencyLightingMode", "TLM_SURFACE_PER_PIXEL_LIGHTING"))
    set_prop(mat, "two_sided", True)
    node, spec = custom(ctx, "glass.hlsl", x=-400, y=0)
    pbr_outputs(ctx, node, {"Normal": ("MP_NORMAL",), "Opacity": ("MP_OPACITY",)})
    s = new(mat, "MaterialExpressionConstant", 100, 500)
    s.set_editor_property("r", 0.9)
    mel.connect_material_property(s, "", prop("MP_SPECULAR"))


def m_aircraft(mat, ctx):
    try:
        mat.set_editor_property("shading_model", enum_val("MaterialShadingModel", "MSM_CLEAR_COAT"))
    except Exception:
        warn("clear coat shading model unavailable: plain lit paint")
    node, spec = custom(ctx, "aircraft.hlsl", x=-400, y=0)
    pbr_outputs(ctx, node, {k: v for k, v in EXTRAS_PBR.items() if k in ("Metallic", "ClearCoat", "ClearCoatRough")})


def unlit(mat, additive):
    mat.set_editor_property("shading_model", enum_val("MaterialShadingModel", "MSM_UNLIT"))
    mat.set_editor_property("blend_mode", enum_val("BlendMode", "BLEND_ADDITIVE" if additive else "BLEND_TRANSLUCENT"))
    set_prop(mat, "two_sided", True)
    set_prop(mat, "apply_fogging", False)
    set_prop(mat, "apply_cloud_fogging", False)


def emissive_from(ctx, node, opacity):
    m = new(ctx.mat, "MaterialExpressionComponentMask", 200, 0)
    for c, v in (("r", True), ("g", True), ("b", True), ("a", False)):
        m.set_editor_property(c, v)
    link(node, "", m, "Input")
    mel.connect_material_property(m, "", prop("MP_EMISSIVE_COLOR"))
    if opacity:
        mel.connect_material_property(node, "Opacity", prop("MP_OPACITY"))


def m_stars(mat, ctx):
    unlit(mat, True)
    node, spec = custom(ctx, "stars.hlsl", x=-400)
    emissive_from(ctx, node, False)


def m_rain(mat, ctx):
    unlit(mat, False)
    node, spec = custom(ctx, "rain.hlsl", x=-400)
    emissive_from(ctx, node, True)


def m_snow(mat, ctx):
    unlit(mat, False)
    node, spec = custom(ctx, "snow.hlsl", x=-400)
    emissive_from(ctx, node, True)


def m_cctv(mat, ctx):
    """F-CCTV-03 as a post-process material (after tonemapping). Apply to a SceneCapture2D, never the main view."""
    mat.set_editor_property("material_domain", enum_val("MaterialDomain", "MD_POST_PROCESS"))
    set_prop(mat, "blendable_location", enum_val("BlendableLocation", "BL_AFTER_TONEMAPPING"))
    uv = new(mat, "MaterialExpressionTextureCoordinate", -1600, 0)
    ctx.cache["uv"] = uv
    uvnodes, scenes = [], []
    for mode in range(7):
        c = new(mat, "MaterialExpressionConstant", -1500, 300 + 120 * mode)
        c.set_editor_property("r", float(mode))
        n, _ = custom(ctx, "cctv_uv.hlsl", {"Mode": (c, "")}, x=-1100, y=300 + 160 * mode, label="CctvUV%d" % mode)
        st = new(mat, "MaterialExpressionSceneTexture", -700, 300 + 160 * mode)
        st.set_editor_property("scene_texture_id", enum_val("SceneTextureId", "PPI_POST_PROCESS_INPUT0"))
        set_prop(st, "filtered", True)
        link(n, "", st, "Coordinates", "UVs")
        uvnodes.append(n)
        scenes.append(st)
    b = {"SR": (scenes[0], "Color"), "SG": (scenes[1], "Color"), "SB": (scenes[2], "Color"),
         "S3": (scenes[3], "Color"), "S4": (scenes[4], "Color"), "S5": (scenes[5], "Color"), "S6": (scenes[6], "Color"),
         "UVG": (uvnodes[1], "")}
    g, _ = custom(ctx, "cctv_grade.hlsl", b, x=-200, y=0)
    emissive_from(ctx, g, False)


# ------------------------------------------------------------------------------------------------ instances
def make_instance(name, parent, scalars=None, vectors=None):
    path = "%s/%s" % (LOOK_DIR, name)
    try:
        if parent is None:
            return None
        mi = eal.load_asset(path) if eal.does_asset_exist(path) else tools.create_asset(name, LOOK_DIR, unreal.MaterialInstanceConstant, unreal.MaterialInstanceConstantFactoryNew())
        mi.set_editor_property("parent", parent)
        for k, v in (scalars or {}).items():
            mel.set_material_instance_scalar_parameter_value(mi, k, v)
        for k, v in (vectors or {}).items():
            mel.set_material_instance_vector_parameter_value(mi, k, unreal.LinearColor(*v))
        mel.update_material_instance(mi)
        eal.save_loaded_asset(mi)
        CREATED.append(path)
    except Exception:
        FAILED.append(path)
        warn("instance %s failed:\n%s" % (name, traceback.format_exc()))


def main():
    log("start; project dir %s" % PROJECT)
    if not os.path.isdir(HLSL_DIR):
        warn("missing %s - cannot build materials" % HLSL_DIR)
        return
    eal.make_directory(LOOK_DIR)
    STATE["tex"] = import_textures()
    make_mpc()
    ground = build("M_DfGround", m_ground, fallback=True)
    building = build("M_DfBuilding", m_building, fallback=True)
    water = build("M_DfWater", m_water)
    glass = build("M_DfGlass", m_glass)
    air = build("M_DfAircraftPaint", m_aircraft)
    stars = build("M_DfStars", m_stars)
    rain = build("M_DfRain", m_rain)
    snow = build("M_DfSnow", m_snow)
    build("PP_DfCctv", m_cctv)

    # airport section materials (Terrain, Pavement, Markings, Roads) - see INTEGRATION_look.md
    make_instance("MI_DfTerrain", ground, {"Mode": 0.0})
    make_instance("MI_DfPavement", ground, {"Mode": 1.0})
    make_instance("MI_DfMarkings", ground, {"Mode": 3.0})
    make_instance("MI_DfRoads", ground, {"Mode": 2.0})
    make_instance("MI_DfBuildings", building)
    make_instance("MI_DfWater_Bay", water)
    make_instance("MI_DfGlass_Clear", glass)
    make_instance("MI_DfGlass_Tinted", glass, vectors={"Tint": (0.04, 0.07, 0.09, 1.0)}, scalars={"BaseOpacity": 0.25})
    make_instance("MI_DfAircraft_White", air, vectors={"PaintTint": (0.82, 0.83, 0.85, 1.0)})
    for i, (spacing, dens, hh) in enumerate(((0.25, 0.6, 20.0), (0.5, 0.8, 20.0), (1.0, 1.0, 20.0))):
        make_instance("MI_DfRain_%d" % i, rain, {"Spacing": spacing, "LayerDensity": dens, "HalfHeight": hh})
        make_instance("MI_DfSnow_%d" % i, snow, {"CellSize": spacing * 2.0, "LayerDensity": dens, "HalfHeight": hh})
    log("done. created %d assets, %d failed: %s" % (len(CREATED), len(FAILED), FAILED))
    log("NOW: open the Output Log, filter 'error', and look for shader compile errors; then follow INTEGRATION_look.md checklist.")


main()
