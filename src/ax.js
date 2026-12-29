// Fixed JXA program. Parameters are data in the environment.
ObjC.import("Foundation")
function run() {
    const env = $.NSProcessInfo.processInfo.environment
    const op = ObjC.unwrap(env.objectForKey("NP_OP"))
    const target = ObjC.unwrap(env.objectForKey("NP_NAME"))
    const se = Application("System Events")
    if (op === "manage_window") {
        const q = JSON.parse(ObjC.unwrap(env.objectForKey("NP_ACTION")))
        const matches = []
        for (const app of se.applicationProcesses.whose({visible:true})()) {
            for (const w of app.windows()) if (w.name() === target) matches.push(w)
        }
        if (matches.length !== 1) throw Error("Expected one matching window")
        const w = matches[0]
        if (w.name() !== target) throw Error("Window changed")
        let ok = false
        if (q.action === "position") {
            w.position = [q.x, q.y]
            const pos = w.position()
            ok = pos[0] === q.x && pos[1] === q.y
        } else if (q.action === "resize") {
            w.size = [q.width, q.height]
            const size = w.size()
            ok = size[0] === q.width && size[1] === q.height
        } else {
            const attr = w.attributes.byName("AXMinimized")
            attr.value = q.action === "minimize"
            ok = Boolean(attr.value()) === (q.action === "minimize")
        }
        return JSON.stringify({status:ok ? "verified" : "unknown"})
    }
    if (op === "windows") {
        const titles = []
        for (const app of se.applicationProcesses.whose({visible:true})()) {
            for (const w of app.windows()) {
                const name = w.name()
                if (name) titles.push(name.slice(0,96))
                if (titles.length===32) return JSON.stringify(titles)
            }
        }
        return JSON.stringify(titles)
    }
    const action = op==="act_ui" && JSON.parse(ObjC.unwrap(env.objectForKey("NP_ACTION")))
    if (op === "focus_window") {
        for (const p of se.applicationProcesses.whose({visible:true})()) {
            for (const w of p.windows()) {
                if (w.name() === target) {
                    p.frontmost = true
                    w.actions.byName("AXRaise").perform()
                    return "true"
                }
            }
        }
        throw Error("Window not found")
    }
    const p = se.applicationProcesses.whose({frontmost:true})()[0]
    if (!p || !p.windows.length) throw Error("No foreground window")
    const queue = [{el:p.windows[0],parent:null}]
    const results = []
    const scope = (action || op==="inspect_ui") && {pid:p.unixId(),window:p.windows[0].name() || ""}

    for (let i=0; i<queue.length && i<200; i++) {
        const {el,parent} = queue[i]
        let name="",role=""
        try { role=el.role() } catch (_) {}
        try { name=el.name() || el.description() || "" } catch (_) {}
        const item={name,role,parent,index:i}
        if (scope) {
            item.pid=scope.pid
            item.window=scope.window
            try { item.identifier=el.attributes.byName("AXIdentifier").value() || "" } catch (_) {}
        }
        if (action && i===action.element.index) {
            for (const key of ["pid","window","identifier","index","parent","role","name"]) {
                if (item[key]!==action.element[key]) throw Error("Stale element")
            }
            if (typeof action.text==="string") {
                if (role!=="AXTextField" && role!=="AXTextArea") throw Error("Not editable")
                if (el.subrole()==="AXSecureTextField") throw Error("Protected field")
                el.value=action.text
            } else el.actions.byName("AXPress").perform()
            return "true"
        }
        if (name && name===target) {
            if (op==="find_element") return JSON.stringify(item)
            if (op==="click_element") {
                el.actions.byName("AXPress").perform()
                return "true"
            }
        }
        results.push(item)
        try {
            for (const child of el.uiElements()) {
                if (queue.length>=200) break
                queue.push({el:child,parent:i})
            }
        } catch (_) {}
    }
    if (action || op==="click_element") throw Error("Element not found")
    return JSON.stringify(op==="find_element"?null:results)
}
