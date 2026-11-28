#!/usr/bin/env python3
"""Run the Orb's mouse-driven Creative workflow in a fresh disposable Sunrise save."""
import argparse
import gzip
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--image", required=True, type=Path)
parser.add_argument("--resources", required=True, type=Path)
parser.add_argument("--evidence", required=True, type=Path)
parser.add_argument("--litematic", type=Path, help="Two-region Litematica fixture with bricks and gold")
parser.add_argument("--wands", action="store_true", help="Run the focused wand, Air outline, and caret checks")
parser.add_argument("--release-shapes", action="store_true", help="Check the starter Orb, selection reset, and all placement axes")
args = parser.parse_args()
command_modifier = "cmd" if sys.platform == "darwin" else "ctrl"
output = args.evidence.resolve()
output.mkdir(parents=True, exist_ok=True)
world = Path(tempfile.mkdtemp(prefix="creative-", dir=output))
socket = Path(f"/tmp/sce-orb-qa-{os.getpid()}.sock")
(world / "options.txt").write_text(
    "renderDistance:4\nsimulationDistance:4\npauseOnLostFocus:false\nguiScale:2\n"
    "soundCategory_master:0.3\ntutorialStep:none\n"
)
env = dict(os.environ, SUNRISE_HOME=str(output / "sunrise-home"), SUNRISE_AUDIO="1")
env.pop("SUNRISE_SESSION_FILE", None)
world_name = "Orb-Release-QA" if args.release_shapes else "Orb-Wand-QA" if args.wands else "Orb Creative QA"


def ctl(*arguments, timeout=20):
    run = subprocess.run(
        [args.image / "sunrise-ctl", "--socket", socket, "--timeout", str(timeout), *map(str, arguments)],
        capture_output=True, text=True, timeout=timeout + 5,
    )
    if run.returncode:
        raise RuntimeError((arguments, run.stdout, run.stderr))
    return json.loads(run.stdout)


def wait_for(check, description, seconds=40):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        result = check()
        if result:
            return result
        time.sleep(0.2)
    raise RuntimeError(f"Timed out waiting for {description}")


def command(text):
    result = ctl("command", text)
    if not result.get("success"):
        raise RuntimeError((text, result))
    return result


def mouse(button):
    # click-at emits window events through the mouse hooks. The socket's
    # mouse command goes straight to the game's vanilla mappings.
    ctl("click-at", 240, 150, *(["right"] if button == "right" else []))
    ctl("wait", 4)


def click(x, y):
    screen = ctl("screen")
    width, height = 480, 300
    if isinstance(screen.get("width"), (int, float)) and "height" in screen:
        width, height = screen["width"], screen["height"]
    scale = min((width - 12) / 382, (height - 12) / 244, 1.35)
    left, top = (width - 382 * scale) // 2, (height - 244 * scale) // 2
    ctl("click-at", int(left + x * scale), int(top + y * scale))
    ctl("wait", 4)


def aim(x, y, z):
    ctl("look-at", "block", x, y, z)
    ctl("wait", 5)


def block(point):
    return ctl("block", *point).get("block")


def held_orb():
    item = ctl("state").get("held") or {}
    return "Orb of Creation" in item.get("components", "")


with (output / "runtime.log").open("w") as log:
    process = subprocess.Popen([
        args.image / "sunrise-client", "--offscreen", "--width", "960", "--height", "600",
        "--creative", "--seed", "7112026", "--world", world_name, "--name", "SCEQA",
        "--resources", args.resources, "--game-dir", world, "--render-distance", "4",
        "--control-socket", socket,
    ], cwd=world, env=env, stdout=log, stderr=subprocess.STDOUT)
    try:
        def started():
            if process.poll() is not None:
                raise RuntimeError(f"Sunrise exited with {process.returncode}. See {output / 'runtime.log'}")
            return socket.exists()

        wait_for(started, "control socket", 180)
        ctl("wait-for", "loaded", "--timeout", 240, timeout=250)
        command("tp @s 8.5 160 8.5")
        ctl("wait", 20)
        command("fill 5 159 5 11 159 13 minecraft:stone")
        command("setblock 8 160 10 minecraft:stone_bricks")
        command("setblock 9 161 10 minecraft:stone_bricks")
        command("tp @s 8.5 160 8.5")
        a, b = (8, 160, 10), (9, 161, 10)
        if args.release_shapes:
            ctl("select", "1")
            wait_for(held_orb, "starter Orb in a new Creative world")
        ctl("chat", "/sce remote")
        wait_for(held_orb, "Orb of Creation granted by /sce remote")
        assert ctl("inventory")["counts"].get("minecraft:echo_shard") == 1
        ctl("chat", "/sce r")
        ctl("wait", 7)
        assert ctl("inventory")["counts"].get("minecraft:echo_shard") == 1
        command("clear @s minecraft:echo_shard")
        wait_for(lambda: not ctl("inventory")["counts"].get("minecraft:echo_shard"), "Orb removed from inventory")
        ctl("chat", "/sce r")
        wait_for(held_orb, "Orb of Creation granted by /sce r")
        ctl("screenshot", output / "orb-held.png")
        print("Passed both item-grant commands and duplicate prevention.", flush=True)
        def screen(name):
            return wait_for(lambda: ctl("state").get("screen") == name, name)

        def chat_message(message):
            return wait_for(lambda: message in str(ctl("chat-log", 24)["chat"]), message, 12)

        def key(name, modifier=None):
            if modifier:
                ctl("key", modifier, "down")
            ctl("key", name, "tap")
            if modifier:
                ctl("key", modifier, "up")
            ctl("wait", 4)

        def enter(text):
            ctl("type", text)
            ctl("wait", 4)

        def shot(name):
            ctl("screenshot", output / f"{name}.png")

        def orb():
            screen("playing")
            mouse("right")
            if ctl("state").get("screen") == "playing":
                # Reopening a world through the control socket can leave the first click acquiring focus.
                ctl("wait", 8)
                if ctl("state").get("screen") == "playing":
                    mouse("right")
            screen("mod")

        if args.release_shapes:
            ctl("chat", "/sce pos1 8 160 10")
            ctl("chat", "/sce pos2 9 161 10")
            ctl("key", "shift", "down")
            mouse("right")
            ctl("key", "shift", "up")
            screen("playing")
            ctl("chat", "/sce gradient add Cleared")
            chat_message("Select a row of at least two blocks first")
            orb()
            shot("selection-help")
            click(190, 14)
            click(215, 85)
            enter("minecraft:lime_concrete")
            key("enter")
            key("esc")
            screen("playing")
            clear = ctl("command", "fill 19 160 20 52 168 43 minecraft:air")
            assert clear.get("success") or "No blocks were filled" in clear.get("chat", []), clear

            def prepare(x, z, row):
                ctl("chat", f"/sce pos1 {x} 159 {z}")
                orb()
                click(56, 57)
                if row == 5:
                    shot("primitive-shapes")
                click(56, 78 + 17 * row)

            def anchored():
                click(185, 216)
                screen("playing")

            for shape, row, x, solid, empty in [
                ("dome", 5, 20, (24, 168, 26), (20, 168, 26)),
                ("torus", 6, 31, (38, 164, 26), (35, 164, 26)),
                ("wedge", 7, 42, (50, 168, 26), (42, 168, 26)),
            ]:
                prepare(x, 22, row)
                anchored()
                key("p", command_modifier)
                wait_for(lambda: block(solid) == "minecraft:lime_concrete", f"{shape} occupied voxel")
                assert block(empty) == "minecraft:air", (shape, empty, block(empty))

            command("setblock 35 171 12 minecraft:stone")
            command("tp @s 35.5 172 12.5")
            ctl("look-at", 35.5, 162, 26.5)
            shot("shape-gallery")
            command("tp @s 8.5 160 8.5")

            for i, (axis, modifier, x, solid, empty) in enumerate([
                ("z", "shift", 21, (22, 162, 42), (22, 166, 36)),
                ("x", "key.keyboard.left.alt", 33, (39, 161, 38), (33, 165, 38)),
                ("y", None, 44, (48, 166, 37), (44, 166, 39)),
            ]):
                prepare(x, 36, 2)
                if i == 0:
                    for y, size in [(133, "3"), (154, "7"), (175, "5")]:
                        click(103, y)
                        enter(size)
                    click(215, 85)
                    enter("minecraft:oak_log")
                    key("enter")
                anchored()
                key("r", modifier)
                shot(f"rotate-cylinder-{axis}")
                key("p", command_modifier)
                wait_for(lambda: block(solid) == "minecraft:oak_log", f"rotated cylinder around {axis}")
                assert f"axis={axis}" in str(ctl("block", *solid)), (axis, ctl("block", *solid))
                assert block(empty) == "minecraft:air", (axis, empty, block(empty))

            command("clear @s minecraft:echo_shard")
            ctl("save")
            ctl("pause")
            screen("paused")
            quit_button = wait_for(lambda: next(
                (button["label"] for button in ctl("screen")["buttons"] if "quit" in button["label"].lower()), None,
            ), "Save and Quit button", 15)
            ctl("click-button", quit_button)
            screen("title")
            ctl("open", world_name, 7112026, timeout=120)
            ctl("wait-for", "loaded", "--timeout", 240, timeout=250)
            ctl("wait", 12)
            assert "minecraft:echo_shard" not in ctl("inventory")["counts"]
            print("Passed the new Creative starter, selection clear, eight-shape picker, all three placement axes, and reopen.", flush=True)
            sys.exit(0)

        if args.wands:
            def shift_click(button):
                ctl("key", "shift", "down")
                mouse(button)
                ctl("key", "shift", "up")

            wand_models = {
                "ringbound", "three_prong", "orbit_rail", "compass", "gyroscope",
                "court_scepter", "open_hook", "twin_rail", "spiral_grip", "floating_tip",
            }

            def held_wand(name, size, material_name="Gold Block"):
                stack = ctl("state").get("held") or {}
                components = str(stack.get("components", ""))
                if name not in components:
                    return None
                assert "minecraft:lore" in components and material_name in components, components
                actual = re.search(r"size[^0-9\[]*\[(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\]", components)
                model = re.search(r"sunrise_creative_editor:wand_([a-z_]+)", components)
                if not actual or tuple(map(int, actual.groups())) != size or not model:
                    return None
                assert model[1] in wand_models, components
                return model[1]

            command("fill 7 160 12 10 163 12 minecraft:white_concrete")
            command("setblock 8 160 14 minecraft:red_concrete")
            command("tp @s 8.5 160 10.5")
            ctl("chat", "/sce pos1 8 159 13")
            ctl("look-at", 8.5, 160.5, 14.5)
            orb()
            click(215, 102)
            enter("oak_sign")
            shot("fill-sign-results")
            key("enter")
            click(190, 14)
            click(263, 191)
            screen("mod")
            assert held_orb(), "A sign selected on Fill must not carry over into a wand"
            for block_name in ("oak_sign", "oak_hanging_sign", "painting", "stone_slab", "glass"):
                click(215, 85)
                enter(block_name)
                shot(f"primitive-search-{block_name}")
            click(215, 85)
            enter("minecraft:oak_sign")
            key("enter")
            shot("primitive-sign-rejected")
            key("esc")
            screen("mod")
            click(56, 57)
            click(56, 95)  # Cuboid
            click(103, 112)
            enter("2")
            click(215, 85)
            enter("minecraft:air")
            key("enter")
            click(185, 216)  # Place on A, behind the foreground wall.
            screen("playing")
            ctl("wait", 8)
            for i in range(5):
                shot(f"air-outline-phase-{i}")
                ctl("wait", 6)
            assert block((8, 160, 12)) == "minecraft:white_concrete"
            assert block((8, 160, 14)) == "minecraft:red_concrete"
            key("esc")
            shot("air-outline-cancelled")
            assert block((8, 160, 14)) == "minecraft:red_concrete"
            command("fill 7 160 12 10 163 12 minecraft:air")
            command("setblock 8 160 14 minecraft:air")
            print("Captured Air outline through solid terrain at five pulse phases and verified cancellation.", flush=True)

            orb()
            click(262, 191)
            screen("playing")
            wait_for(lambda: held_wand("Cuboid Voiding Wand", (2, 2, 2), "Air"), "voiding wand name and Air tooltip")
            shot("voiding-wand-held")
            ctl("select", "1")
            wait_for(held_orb, "Orb back in hand")
            orb()
            click(215, 85)
            enter("gold_block")
            for i in range(6):
                shot(f"wand-caret-phase-{i}")
                time.sleep(0.17)
            key("enter")
            shot("primitive-make-wand")
            click(262, 191)
            screen("playing")
            name = "Cuboid Wand"
            model = wait_for(lambda: held_wand(name, (2, 2, 2)), "new Cuboid Wand and its sprite")
            shot("wand-held")
            shift_click("left")
            wait_for(lambda: held_wand(name, (1, 1, 1)), "wand shrunk to 1 × 1 × 1")
            shift_click("left")
            wait_for(lambda: held_wand(name, (1, 1, 1)), "minimum wand size")
            shift_click("right")
            wait_for(lambda: held_wand(name, (2, 2, 2)), "wand grown uniformly")

            command("setblock 8 162 9 minecraft:stone")
            command("tp @s 8.5 163 9.15")
            ctl("look-at", 8.5, 159.9, 13.5)
            mouse("right")
            screen("playing")
            shot("wand-preview")
            cells = [(x, y, z) for x in (8, 9) for y in (160, 161) for z in (13, 14)]
            assert all(block(p) == "minecraft:air" for p in cells)
            key("right")  # Wands have no nudge.
            for hotkey in ("r", "r", "r", "r", "i", "i", "m", "m"):
                key(hotkey)
            mouse("right")
            wait_for(lambda: all(block(p) == "minecraft:gold_block" for p in cells), "right-click wand commit")
            ctl("look-at", 11.5, 159.9, 11.5)
            mouse("right")
            screen("playing")
            mouse("right")
            wait_for(lambda: block((11, 160, 11)) == "minecraft:gold_block", "repeat placement with same wand")
            ctl("select", "1")
            wait_for(held_orb, "Orb back in hand")
            orb()
            click(215, 85)
            enter("minecraft:copper_block")
            key("enter")
            click(263, 191)
            screen("playing")
            wait_for(lambda: held_wand(name, (2, 2, 2), "Copper Block"), "same-shaped wand with copper tooltip")
            ctl("select", "1")
            wait_for(held_orb, "Orb back in hand")
            orb()
            click(193, 59)
            click(193, 94)  # Gradient
            click(263, 191)
            screen("playing")
            wait_for(lambda: held_wand("Cuboid Gradient Wand", (2, 2, 2), "Gray-White"), "gradient wand name and sprite")
            shot("gradient-wand-held")

            ctl("select", "3")  # Orb, Voiding Wand, Gold Wand.
            assert wait_for(lambda: held_wand(name, (2, 2, 2)), "Gold Wand back in hand") == model
            ctl("wait", 6)
            ctl("save")
            ctl("pause")
            screen("paused")
            quit_button = wait_for(lambda: next(
                (button["label"] for button in ctl("screen")["buttons"] if "quit" in button["label"].lower()), None,
            ), "Save and Quit button", 15)
            ctl("click-button", quit_button)
            screen("title")
            ctl("open", world_name, 7112026, timeout=120)
            ctl("wait-for", "loaded", "--timeout", 240, timeout=250)
            assert wait_for(lambda: held_wand(name, (2, 2, 2)), "wand still held after restart") == model
            assert block((11, 160, 11)) == "minecraft:gold_block"
            print("Verified the solid wand's material, size and sprite after reopening the world.", flush=True)
            print("Passed wand creation, minimum size, grow, preview, two commits, saved size/sprite, and solid and gradient tooltip labels.", flush=True)
            sys.exit(0)

        orb()
        shot("fill-disabled")
        click(116, 14)
        shot("paste-disabled")
        key("esc")
        screen("playing")

        aim(*a)
        mouse("left")
        ctl("chat", "/sce gradient add Single")
        chat_message("single block")
        aim(*b)
        ctl("key", "shift", "down")
        mouse("left")
        ctl("key", "shift", "up")
        shot("selection")
        assert block(a) == block(b) == "minecraft:stone_bricks", "Orb selection mined blocks"
        ctl("chat", "/sce gradient add Too Wide")
        chat_message("one block wide")
        ctl("chat", "/sce pos2 8 161 10")
        ctl("chat", "/sce gradient add Local Test")
        chat_message("Saved gradient Local Test")
        presets = world / "sunrise-mod-data/sunrise_creative_editor/presets.json"
        assert json.loads(presets.read_text())["Local Test"] == ["minecraft:stone_bricks", "minecraft:air"]
        ctl("chat", "/sce gradient remove Local Test")
        chat_message("Removed gradient Local Test")
        assert "Local Test" not in json.loads(presets.read_text())
        ctl("chat", "/sce pos2 9 161 10")
        print("Passed mouse selection and custom gradient capture, validation, and removal.", flush=True)

        orb()  # Clipboard was the last active tab.
        shot("clipboard-remembered")
        click(43, 14)
        click(89, 76)  # Select None
        shot("unchecked-replacement")
        click(119, 76)  # Invert to select Stone Bricks
        click(18, 114)  # Toggle its texture tile off and on
        click(18, 114)
        click(215, 102)
        enter("wall")
        shot("block-search-wall")
        click(368, 194)  # Scroll to trailing matches.
        shot("block-search-wall-scrolled")
        click(215, 102)
        enter("cobblestone wall")
        key("tab")
        shot("block-search-cobblestone-wall")
        click(215, 102)
        enter("calc")
        key("tab")
        shot("fill-solid")
        click(192, 76)
        click(192, 111)
        shot("fill-gradient")
        click(267, 148)  # Gray-White dithering
        settings = world / "sunrise-mod-data/sunrise_creative_editor/editor-settings.json"
        wait_for(settings.is_file, "saved gradient dithering")
        assert json.loads(settings.read_text())["dithering"]["Gray-White"] > 1
        click(301, 76)  # Choose another gradient and confirm independent memory
        click(300, 112)
        click(301, 76)
        click(300, 96)
        shot("remembered-dithering")
        click(249, 148)  # Restore straight bands
        click(270, 216)  # Single-click Apply
        wait_for(lambda: block(a) == "minecraft:andesite" and block(b) == "minecraft:white_concrete", "one-click gradient apply")
        assert block((9, 160, 10)) == "minecraft:air", "Fill replaced excluded air"
        click(40, 216)
        wait_for(lambda: block(a) == block(b) == "minecraft:stone_bricks", "gradient undo")
        click(107, 216)
        wait_for(lambda: block(a) == "minecraft:andesite" and block(b) == "minecraft:white_concrete", "gradient redo")
        print("Passed block substring search, replacement controls, per-gradient randomness, Fill, undo, and redo.", flush=True)

        click(339, 14)
        shot("hotkeys")
        ctl("scroll-at", 240, 150, -6)
        ctl("wait", 4)
        shot("hotkeys-scrolled")
        ctl("scroll-at", 240, 150, 6)
        ctl("wait", 4)
        click(200, 41)  # Rebind Open Orb
        key("k")
        shot("hotkeys-rebound")
        key("esc")
        screen("playing")
        key("k")
        screen("mod")
        click(347, 41)  # Restore right-click without leaving Hotkeys.
        print("Passed Hotkeys scrolling, rebinding, and Escape.", flush=True)

        click(116, 14)
        click(95, 106)
        screen("mod")
        click(110, 44)
        enter("orb-qa")
        click(315, 206)
        exported = world / "schematics/orb-qa.schem"
        wait_for(exported.is_file, "Sponge schematic export")
        nbt = gzip.decompress(exported.read_bytes())
        for field in (b"Schematic", b"minecraft:andesite", b"minecraft:white_concrete", b"minecraft:structure_void"):
            assert field in nbt, f"Missing {field!r} in Sponge schematic"
        screen("playing")
        orb()
        click(95, 106)
        screen("mod")
        click(76, 69)  # Load the existing name and extension.
        click(315, 206)
        shot("overwrite")
        click(214, 162)  # No
        assert gzip.decompress(exported.read_bytes()) == nbt
        click(315, 206)
        click(309, 162)  # Yes
        screen("playing")
        assert exported.is_file()
        orb()
        click(95, 106)
        screen("mod")
        click(110, 44)
        enter("orblite")
        click(311, 44)
        click(315, 206)
        exported_lite = world / "schematics/orblite.litematic"
        wait_for(exported_lite.is_file, "Litematica export")
        for field in (b"Regions", b"BlockStatePalette", b"minecraft:white_concrete", b"minecraft:structure_void"):
            assert field in gzip.decompress(exported_lite.read_bytes()), field
        screen("playing")
        if args.litematic is not None:
            shutil.copyfile(args.litematic, world / "schematics/multi-region.litematic")
        orb()
        click(90, 131)
        screen("mod")
        shot("copy-from-file")
        click(105, 109 if args.litematic else 89)  # orblite.litematic
        click(313, 206)
        screen("mod")
        shot("clipboard-ready")
        click(282, 205)
        wait_for(lambda: ctl("inventory")["counts"].get("minecraft:written_book") == 1, "Build List book")
        inventory = ctl("inventory")
        book = next(item for item in inventory["hotbar"] + inventory["main"] if item["item"] == "minecraft:written_book")
        assert "Andesite × 1" in book["components"], book
        assert "White Concrete × 1" in book["components"], book
        print("Passed both schematic exports, atomic overwrite confirmation, file import, and Build List book.", flush=True)

        key("esc")
        screen("playing")
        key("c", command_modifier)
        shot("copy-shortcut")
        ctl("chat", "/sce pos1 8 160 12")
        orb()
        click(290, 180)  # Change selection to pasted
        click(263, 81)  # Paste on A
        screen("playing")
        ghost = ((8, 161, 12), (9, 162, 12))
        assert all(block(p) == "minecraft:air" for p in ghost)
        shot("ghost-anchored")
        yaw = ctl("state")["player"]["yaw"]
        key("right")
        assert abs(ctl("state")["player"]["yaw"] - yaw) < 0.001, "Nudge moved the camera"
        ctl("scroll-at", 240, 150, 1)
        ctl("wait", 4)
        key("i")
        shot("ghost-inverted")
        shifted = ((9, 163, 12), (10, 162, 12))
        assert all(block(p) == "minecraft:air" for p in shifted)
        key("p", "shift")
        assert all(block(p) == "minecraft:air" for p in shifted), "Shift+P placed the ghost"
        key("p", command_modifier)
        wait_for(lambda: [block(p) for p in shifted] == ["minecraft:andesite", "minecraft:white_concrete"], "inverted placement after X and Y nudges")
        assert block(ghost[0]) == "minecraft:air"
        ctl("chat", "/sce undo")
        wait_for(lambda: all(block(p) == "minecraft:air" for p in shifted), "placement undo")
        print("Passed anchored ghost, arrow-key and wheel nudges, inversion, Cmd/Ctrl+P placement, and undo.", flush=True)

        command("setblock 8 161 32 minecraft:stone")
        ctl("look-at", 8.5, 161.5, 32.5)
        ctl("wait", 8)
        key("v", command_modifier)
        shot("long-range-ghost")
        key("t")
        screen("playing")  # T locks the anchor instead of opening chat.
        ctl("look-at", 8.5, 161.5, 13.5)
        ctl("wait", 4)
        for movement_key, axis, sign in (("w", 2, 1), ("s", 2, -1), ("a", 0, 1), ("d", 0, -1)):
            before = ctl("state")["player"]["position"][axis]
            ctl("key", movement_key, "down")
            ctl("wait", 6)
            ctl("key", movement_key, "up")
            ctl("wait", 8)
            moved = ctl("state")["player"]["position"][axis]
            assert (moved - before) * sign > 0.1, (movement_key, before, moved)
        key("right")  # Looking south, right is west.
        key("p", command_modifier)
        distant = ((7, 161, 31), (8, 162, 31))
        wait_for(lambda: [block(p) for p in distant] == ["minecraft:andesite", "minecraft:white_concrete"], "locked long-range paste")
        key("v", command_modifier)
        key("esc")
        assert ctl("state")["screen"] == "playing", "Escape paused the game during placement"
        print("Passed shortcut paste, long-range targeting, WASD, anchor lock, and Escape cancellation.", flush=True)

        ctl("chat", "/sce pos1 8 160 14")
        orb()
        click(190, 14)
        click(56, 57)
        click(56, 95)  # Cuboid in the shape dropdown
        shot("primitive-default-dimensions")
        click(103, 112)  # All
        enter("2")
        click(193, 59)
        click(193, 78)  # Solid
        shot("primitives")
        click(185, 216)  # Place on A
        screen("playing")
        key("p", command_modifier)
        cells = [(x,y,z) for x in (8,9) for y in (161,162) for z in (14,15)]
        wait_for(lambda: all(block(p) == "minecraft:calcite" for p in cells), "2 × 2 × 2 cuboid")
        ctl("chat", "/sce pos1 12 160 14")
        orb()
        click(56, 57)
        click(56, 145)  # Cone in the shape dropdown
        click(103, 112)
        enter("5")
        click(103, 133)  # Width only, leaving Height and Depth at 5
        enter("7")
        shot("primitive-cone-size")
        click(185, 216)  # Place on A
        screen("playing")
        key("p", command_modifier)
        wait_for(lambda: block((15, 165, 16)) == "minecraft:calcite", "height-five cone tip")
        assert block((18, 161, 16)) == "minecraft:calcite", "custom width did not apply"
        assert block((12, 161, 14)) == "minecraft:air", "cone base was not elliptical"
        assert block((16, 165, 16)) == "minecraft:air", "cone did not narrow at its tip"
        # Both pitch directions attach to the occupied tip of a cone.
        command("setblock 24 167 20 minecraft:stone")
        command("setblock 24 159 26 minecraft:stone")
        command("tp @s 24.5 168 20.15")
        ctl("look-at", 24.5, 159.9, 26.5)
        orb()
        click(103, 112)
        enter("5")
        click(333, 216)  # Let Me Place
        screen("playing")
        key("i")
        shot("inverted-cone-aiming-down")
        key("p", command_modifier)
        wait_for(lambda: block((24, 160, 26)) == "minecraft:calcite", "inverted cone anchors its bottom tip")
        assert block((25, 160, 26)) == "minecraft:air"
        assert block((25, 164, 26)) == "minecraft:calcite"
        command("setblock 24 159 29 minecraft:stone")
        command("setblock 24 166 33 minecraft:stone")
        command("tp @s 24.5 160 29.5")
        ctl("look-at", 24.5, 166.1, 33.5)
        orb()
        click(333, 216)
        screen("playing")
        shot("cone-aiming-up")
        key("p", command_modifier)
        wait_for(lambda: block((24, 165, 33)) == "minecraft:calcite", "cone anchors its top tip from below")
        assert block((25, 165, 33)) == "minecraft:air"
        assert block((25, 161, 33)) == "minecraft:calcite"

        ctl("chat", "/sce pos1 21 160 14")
        command("setblock 22 162 15 minecraft:dirt")
        orb()
        click(56, 57)
        click(56, 95)
        click(65, 84)  # Hollow
        click(103, 112)
        enter("3")
        click(185, 216)
        screen("playing")
        key("p", command_modifier)
        points = [(x, y, z) for x in range(21, 24) for y in range(161, 164) for z in range(14, 17)]
        wait_for(lambda: block((21, 161, 14)) == "minecraft:calcite", "hollow cuboid placement")
        assert all(block(p) == ("minecraft:air" if p == (22, 162, 15) else "minecraft:calcite")
                   for p in points), "hollow cuboid has a hole or a filled center"

        command("tp @s 7.5 160 10.5")
        command("setblock 8 160 12 minecraft:red_concrete")
        ctl("chat", "/sce pos1 8 159 12")
        ctl("look-at", 8.5, 160.45, 12.5)
        orb()
        click(65, 84)  # Solid shell toggle off for this air-filled cuboid.
        click(103, 112)
        enter("2")
        click(215, 85)
        enter("minecraft:air")
        key("enter")
        shot("air-primitive")
        click(185, 216)
        screen("playing")
        ctl("wait", 18)
        shot("air-preview-fade-first")
        ctl("wait", 8)
        shot("air-preview-fade-second")
        assert block((8, 160, 12)) == "minecraft:red_concrete", "preview changed the world"
        key("esc")
        assert block((8, 160, 12)) == "minecraft:red_concrete", "cancelling deleted a block"
        ctl("wait", 15)
        shot("air-preview-restored")
        orb()
        click(185, 216)
        screen("playing")
        key("p", command_modifier)
        wait_for(lambda: block((8, 160, 12)) == "minecraft:air", "air primitive clears occupied cells")
        print("Passed top and bottom reticle contacts, hollow shell, and air placement cancellation and commit.", flush=True)
        command("tp @s 8.5 160 8.5")
        command("time set midnight")
        aim(8, 160, 10)
        ctl("wait", 30)
        shot("nightvision-off")
        orb()
        click(267, 14)
        click(230, 72)
        shot("view-palettes")
        click(306, 94)  # Amethyst
        assert json.loads(settings.read_text())["theme"] == "amethyst"
        click(335, 102)
        shot("view-color-presets")
        click(200, 125)  # Red
        assert json.loads(settings.read_text())["colors"][0] == 0xdf5558
        click(231, 102)
        enter("FFAA00")
        key("enter")
        click(71, 45)
        prefs = json.loads(settings.read_text())
        assert prefs["colors"][0] == 0xFFAA00 and prefs["nightvision"], prefs
        shot("view-settings")
        key("esc")
        screen("playing")
        ctl("wait", 20)
        shot("nightvision-on")
        print("Passed master and individual size fields, Cuboid and Cone placement, and saved View Settings.", flush=True)

        command("setblock 14 167 10 minecraft:stone")
        command("tp @s 14.5 168 10.5")
        ctl("chat", "/sce pos1 13 160 13")
        ctl("chat", "/sce pos2 16 163 16")
        ctl("look-at", 14.5, 164, 14.5)
        ctl("wait", 8)
        key("r")
        ctl("look-at", 14.5, 166, 14.5)
        ctl("wait", 8)
        shot("drag-selection")
        key("r")
        shot("selection-after-drag")

        ctl("chat", "/sce pos1 13 160 20")
        ctl("chat", "/sce pos2 18 163 23")
        command("setblock 18 163 23 minecraft:stone")
        command("setblock 21 167 25 minecraft:stone")
        command("tp @s 21.15 168 25.15")
        ctl("look-at", 18.5, 164, 23.5)
        ctl("wait", 8)
        key("r")
        ctl("look-at", 16.5, 164, 21.5)
        ctl("wait", 8)
        shot("drag-corner-inward")
        key("r")
        shot("selection-after-corner-drag")
        orb()
        click(43, 14)
        click(57, 93)  # Replace Air
        click(215, 102)
        enter("minecraft:calcite")
        key("enter")
        click(270, 216)
        wait_for(lambda: block((16, 163, 21)) == "minecraft:calcite", "inward corner drag applies at the new edge")
        assert block((17, 163, 21)) == "minecraft:air", "corner did not shrink X"
        assert block((16, 163, 22)) == "minecraft:air", "corner did not shrink Z"
        key("esc")
        print("Passed inward corner drag on both X and Z axes.", flush=True)

        for i, (preset, materials) in enumerate((
            ("Stronghold", ("stone_bricks", "cracked_stone_bricks", "mossy_stone_bricks")),
            ("Bastion", ("polished_blackstone_bricks", "cracked_polished_blackstone_bricks", "blackstone")),
            ("Ancient City", ("deepslate_bricks", "cracked_deepslate_bricks", "cobbled_deepslate")),
        )):
            x = 24 + i
            ctl("chat", f"/sce pos1 {x} 151 23")
            ctl("chat", f"/sce pos2 {x} 159 23")
            orb()
            if i == 0:
                click(192, 76)
                click(192, 111)
            click(301, 76)
            click(368, 182)  # Jump the gradient scrollbar to its end.
            if i == 0:
                shot("gradient-scrollbar")
            click(300, 110 + 14 * i)
            click(270, 216)
            expected = [f"minecraft:{materials[index]}" for index in (0, 0, 1, 0, 1, 0, 0, 1, 2)]
            wait_for(lambda: [block((x, y, 23)) for y in range(151, 160)] == expected, f"{preset} 112121123 pattern")
            key("esc")
        print("Passed all three repeating gradient presets.", flush=True)
        ctl("chat", "/sce pos1 27 151 23")
        ctl("chat", "/sce pos2 27 157 23")
        orb()
        click(300, 76)
        key("down")  # Rainbow Glass
        key("down")
        key("enter")  # Rainbow Wool
        click(270, 216)
        colors = ("red", "orange", "yellow", "lime", "light_blue", "blue", "purple")
        wait_for(lambda: [block((27, y, 23)) for y in range(151, 158)] ==
                 [f"minecraft:{color}_wool" for color in colors], "keyboard-selected rainbow")
        key("esc")

        states = [f"{color}_{kind}" for color in (*colors, "white", "black", "cyan")
                  for kind in ("wool", "terracotta", "concrete")]
        for x, material in enumerate(states, 26):
            command(f"setblock {x} 153 24 minecraft:{material}")
        ctl("chat", "/sce pos1 26 153 24")
        ctl("chat", "/sce pos2 55 153 24")
        orb()
        click(89, 76)  # None
        shot("replacement-grid")
        click(136, 185)
        shot("replacement-grid-scrollbar")
        key("esc")

        for x, preserve in [(28, False), (29, True)]:
            point = (x, 158, 24)
            command(f"setblock {x} 158 24 minecraft:oak_stairs[facing=east,half=bottom,shape=straight,waterlogged=false]")
            ctl("chat", f"/sce pos1 {x} 158 24")
            orb()
            click(54, 76)  # All
            if not preserve:
                click(192, 76)
                click(192, 95)
                click(210, 102)
                enter("minecraft:stone_brick_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]")
                key("enter")
                shot("solid-stairs-bottom")
                click(236, 141)  # Half
                shot("solid-stairs-top")
            else:
                click(238, 195)  # Preserve existing
            click(270, 216)
            wait_for(lambda: block(point) == "minecraft:stone_brick_stairs", "state-aware fill")
            value = ctl("block", *point)["state"]
            expect = ("facing=east", "half=bottom") if preserve else ("facing=north", "half=top")
            assert all(part in str(value) for part in expect), value
            key("esc")
        print("Passed grid scrollbar, keyboard gradient selection, state preview, and compatible state preservation.", flush=True)
        command("tp @s 8.5 160 8.5")
        command("time set day")

        command("gamemode survival")
        assert ctl("state").get("gamemode") == "survival"
        ctl("chat", "/sce guide")
        screen("mod")
        click(90, 131)
        screen("mod")
        click(105, 69 if args.litematic else 89)
        click(313, 206)
        screen("mod")
        click(282, 205)
        shot("survival-build-list")
        click(322, 205)
        screen("playing")
        ctl("chat", "/sce guide")
        screen("mod")
        click(263, 131)  # Let Me Place
        screen("playing")
        command("tp @s 7.5 160 11.5")
        aim(8, 159, 11)
        shot("ghost-free-survival")
        assert all(block((x, 160, 11)) == "minecraft:air" for x in (8, 9))
        ctl("save")
        print("Passed Survival Clipboard access, material list, and non-writing free placement.", flush=True)
        key("esc")
        ctl("pause")
        screen("paused")
        quit_button = wait_for(lambda: next(
            (button["label"] for button in ctl("screen")["buttons"] if "quit" in button["label"].lower()),
            None,
        ), "Save and Quit button", 10)
        ctl("click-button", quit_button)
        screen("title")
        ctl("open", "Orb-No-Cheats", 7112026, timeout=120)
        ctl("wait-for", "loaded", "--timeout", 240, timeout=250)
        assert ctl("state")["gamemode"] == "survival"
        key("t")
        enter("/sce guide")
        key("enter")
        screen("mod")
        click(90, 131)
        screen("mod")
        click(105, 109 if args.litematic else 89)
        click(313, 206)
        screen("mod")
        click(263, 131)
        screen("playing")
        key("p", command_modifier)
        chat_message("Requires Creative mode or OP to place.")
        print("Passed the no-cheats Survival placement guard.", flush=True)
    except Exception:
        if process.poll() is None and socket.exists():
            try:
                ctl("screenshot", output / "last-frame.png", timeout=5)
                if args.wands:
                    (output / "last-held-item.json").write_text(json.dumps(ctl("state", timeout=5).get("held")))
            except (RuntimeError, subprocess.TimeoutExpired):
                pass
        raise
    finally:
        if process.poll() is None:
            try:
                ctl("quit")
                process.wait(timeout=20)
            except (RuntimeError, subprocess.TimeoutExpired):
                process.terminate()
                try:
                    process.wait(timeout=20)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
        socket.unlink(missing_ok=True)
