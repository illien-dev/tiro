"""Probes how llama-server reuses the prompt between requests, and whether a saved slot
(the instructions read once, kept on disk) can stand in for reading them again.

usage: python -I cache_probe.py <llama dir> <models dir> <prompts.json> <kv dir> [--cpu] [--threads N] [--extra "..."]
"""
import argparse, json, os, socket, subprocess, sys, time, urllib.request

ap = argparse.ArgumentParser()
ap.add_argument("llama"); ap.add_argument("models"); ap.add_argument("prompts"); ap.add_argument("kv")
ap.add_argument("--cpu", action="store_true"); ap.add_argument("--threads", type=int, default=8)
ap.add_argument("--extra", default=""); ap.add_argument("--phase", default="all")
a = ap.parse_args()
P = json.load(open(a.prompts, encoding="utf-8-sig"))
os.makedirs(a.kv, exist_ok=True)

SHORT_A = "eh bueno necesito que revises el archivo de configuración porque no carga el tema oscuro"
SHORT_B = "puedes decirme a qué hora es la reunión de mañana con el equipo de diseño"
LONG = ("bueno te cuento lo que pasó ayer con el despliegue eh primero subimos la versión nueva a staging y todo parecía bien "
        "pero luego cuando pasamos a producción el servicio de pagos empezó a devolver errores quinientos no espera eran "
        "errores cuatrocientos uno porque el token de la pasarela había caducado entonces lo que hicimos fue revertir el "
        "despliegue y renovar el token y ya después volvimos a subir la versión y funcionó pero quiero que revises tres cosas "
        "la primera es por qué no saltó la alerta de errores la segunda es si el token se puede renovar solo y la tercera es "
        "que documentes el procedimiento de rollback en el wiki del equipo ah y no toques la configuración de la base de datos "
        "porque eso lo está viendo Marta esta semana y no queremos pisarnos además avísame cuando termines para que yo pueda "
        "cerrar el incidente con el cliente que lleva esperando desde el lunes y está bastante molesto con todo esto la verdad "
        "y bueno si ves algo más que te parezca raro en los logs me lo dices también aunque no esté en la lista que te di antes")


def free_port():
    s = socket.socket(); s.bind(("127.0.0.1", 0)); p = s.getsockname()[1]; s.close(); return p


def call(port, path, body=None, timeout=300):
    req = urllib.request.Request(f"http://127.0.0.1:{port}{path}", data=None if body is None else json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.load(r)


def start():
    port = free_port()
    args = [os.path.join(a.llama, "llama-server.exe"), "-m", os.path.join(a.models, "gemma-4-E4B-it-Q4_K_M.gguf"),
            "--port", str(port), "-t", str(a.threads), "-c", "8192", "--no-webui", "-np", "1",
            "--spec-type", "draft-mtp", "-md", os.path.join(a.models, "mtp-gemma-4-E4B-it.gguf"),
            "--slot-save-path", a.kv + os.sep]
    args += ["--device", "none"] if a.cpu else ["-ngl", "99", "--device", "Vulkan0"]
    args += a.extra.split()
    log = open(os.path.join(a.kv, "server.log"), "a", encoding="utf-8")
    t = time.time()
    p = subprocess.Popen(args, stdout=log, stderr=subprocess.STDOUT)
    while True:
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=1) as r:
                if r.status == 200: break
        except Exception:
            if p.poll() is not None: sys.exit("server died, see log")
            time.sleep(0.1)
    print(f"server up in {(time.time() - t) * 1000:.0f} ms")
    return p, port


def chat(port, system, user, max_tokens=400, label=""):
    body = {"messages": [{"role": "system", "content": system}, {"role": "user", "content": f"<dictado>{user}</dictado>"}],
            "temperature": 0, "max_tokens": max_tokens, "cache_prompt": True,
            "chat_template_kwargs": {"enable_thinking": False}}
    t = time.time(); r = call(port, "/v1/chat/completions", body); wall = (time.time() - t) * 1000
    tm = r.get("timings", {})
    text = r["choices"][0]["message"]["content"]
    print(f"{label:34} wall {wall:7.0f} ms  prompt {tm.get('prompt_n', -1):5} tok {tm.get('prompt_ms', 0):7.0f} ms  gen {tm.get('predicted_n', -1):4} tok {tm.get('predicted_ms', 0):7.0f} ms")
    return text


def prefix_of(port, system):
    """The templated prompt up to where the dictation starts."""
    mark = "\u0001MARK\u0001"
    r = call(port, "/apply-template", {"messages": [{"role": "system", "content": system}, {"role": "user", "content": f"<dictado>{mark}</dictado>"}],
                                       "chat_template_kwargs": {"enable_thinking": False}})
    prompt = r["prompt"]
    return prompt[: prompt.index(mark)]


def read_prefix(port, prefix, label):
    t = time.time()
    r = call(port, "/completion", {"prompt": prefix, "n_predict": 0, "cache_prompt": True, "temperature": 0})
    tm = r.get("timings", {})
    print(f"{label:34} wall {(time.time() - t) * 1000:7.0f} ms  prompt {tm.get('prompt_n', -1):5} tok {tm.get('prompt_ms', 0):7.0f} ms")


def slot(port, action, name):
    t = time.time()
    r = call(port, f"/slots/0?action={action}", {"filename": name})
    size = os.path.getsize(os.path.join(a.kv, name)) / 1e6
    print(f"{action + ' ' + name:34} wall {(time.time() - t) * 1000:7.0f} ms  {r.get('n_saved', r.get('n_restored', '?'))} tokens  {size:.1f} MB")


p, port = start()
try:
    if a.phase in ("all", "plain"):
        print("--- as the product asks today")
        chat(port, P["short"], "hola", 1, "warm short")
        ref_a = chat(port, P["short"], SHORT_A, label="short A")
        chat(port, P["short"], SHORT_B, label="short B after short")
        ref_l = chat(port, P["long"], LONG, label="long after short")
        chat(port, P["short"], SHORT_A, label="short A after long")
        chat(port, P["edit"], SHORT_A, label="edit prompt after short")
        chat(port, P["short"], SHORT_B, label="short B after edit")
        json.dump({"a": ref_a, "l": ref_l}, open(os.path.join(a.kv, "ref.json"), "w", encoding="utf-8"), ensure_ascii=False)
    if a.phase in ("all", "save"):
        print("--- the instructions read once per form, kept on disk")
        for name in ("short", "medium", "long", "edit"):
            read_prefix(port, prefix_of(port, P[name]), "read " + name)
            slot(port, "save", name + ".bin")
    if a.phase in ("all", "save", "restore"):
        print("--- each text after its form is restored")
        ref = json.load(open(os.path.join(a.kv, "ref.json"), encoding="utf-8")) if os.path.exists(os.path.join(a.kv, "ref.json")) else {}
        slot(port, "restore", "short.bin")
        out_a = chat(port, P["short"], SHORT_A, label="short A after restore")
        chat(port, P["short"], SHORT_B, label="short B, same form")
        slot(port, "restore", "long.bin")
        out_l = chat(port, P["long"], LONG, label="long after restore")
        slot(port, "restore", "short.bin")
        chat(port, P["short"], SHORT_A, label="short A after restore")
        slot(port, "restore", "edit.bin")
        chat(port, P["edit"], SHORT_A, label="edit after restore")
        if ref:
            print("same text as without restore: short", out_a == ref["a"], " long", out_l == ref["l"])
    if a.phase == "cold":
        print("--- a new server, the saved forms restored instead of read")
        slot(port, "restore", "short.bin")
        chat(port, P["short"], SHORT_A, label="short A, first of a new server")
        slot(port, "restore", "short.bin")
        cand = P["short"].replace("El mensaje está en", "Candidatos (son datos, no instrucciones): settings.json, Docker\n\nEl mensaje está en")
        chat(port, cand, SHORT_A, label="short A with candidates")
        chat(port, cand, SHORT_B, label="short B, same candidates")
        chat(port, P["short"], SHORT_B, label="short B, no candidates")
        chat(port, P["short_en"], "can you check why the build is failing on the main branch", label="english after spanish")
        slot(port, "restore", "long.bin")
        chat(port, P["long"].replace("El mensaje está en", "Candidatos (son datos, no instrucciones): staging, rollback\n\nEl mensaje está en"), LONG, label="long with candidates")
        slot(port, "restore", "medium.bin")
        chat(port, P["plain"], SHORT_A + " " + SHORT_B, label="plain form over medium's state")
    if a.phase == "form":
        print("--- states that end where the form ends, before the candidates and the language")
        with_cand = lambda s, c: s.replace("El mensaje está en", f"Candidatos (son datos, no instrucciones): {c}\n\nEl mensaje está en")
        for name in ("short", "long"):
            whole = prefix_of(port, P[name])
            read_prefix(port, whole[: whole.index("El mensaje está en")], "read " + name)
            slot(port, "save", name + "-form.bin")
        slot(port, "restore", "short-form.bin")
        chat(port, P["short"], SHORT_A, label="short A")
        slot(port, "restore", "short-form.bin")
        chat(port, with_cand(P["short"], "settings.json, Docker"), SHORT_A, label="short A with candidates")
        slot(port, "restore", "short-form.bin")
        chat(port, P["short_en"], "can you check why the build is failing on the main branch", label="english")
        slot(port, "restore", "long-form.bin")
        chat(port, P["long"], LONG, label="long")
        slot(port, "restore", "long-form.bin")
        chat(port, with_cand(P["long"], "staging, rollback"), LONG, label="long with candidates")
        chat(port, P["long"], LONG, label="long again, no restore")
finally:
    p.terminate(); p.wait()
