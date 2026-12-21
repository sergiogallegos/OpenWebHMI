import {
  catalogProfile,
  type MachineProfile,
} from "../../../../examples/machine-profiles/catalog";
import { useState } from "react";
import {
  graphicsCatalog,
  projectPalettes,
} from "@openwebhmi/component-library";
import { ProjectPalette, paletteStyle } from "./ProjectPalette";
import "./GraphicsCatalog.css";

interface CatalogProps {
  close: () => void;
  createMachine: (profile: MachineProfile) => void;
}
export function GraphicsCatalog({ close, createMachine }: CatalogProps) {
  const [search, setSearch] = useState("");
  const [group, setGroup] = useState("");
  const [kind, setKind] = useState("Button");
  const [name, setName] = useState("OpenWebHMI");
  const [mode, setMode] = useState<"light" | "dark">("light");
  const theme = { ...projectPalettes[name], mode };
  const matches = graphicsCatalog.filter(
    (entry) =>
      (!group || group === entry.group) &&
      [
        entry.definition.kind,
        entry.purpose,
        entry.group,
        entry.access,
        ...entry.definition.bindableProps,
      ]
        .join(" ")
        .toLowerCase()
        .includes(search.trim().toLowerCase()),
  );
  const selected =
    matches.find((entry) => entry.definition.kind === kind) ?? matches[0];
  const definition = selected?.definition;
  return (
    <main className="graphics">
      <header>
        <div>
          <h1>Graphics catalog</h1>Explore built-in components with no gateway
          connection.
        </div>
        <button onClick={close}>Back to Designer</button>
      </header>
      <div className="graphics-grid">
        <aside>
          <input
            type="search"
            aria-label="Search graphics"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            placeholder="Search by purpose or binding"
          />
          <select
            aria-label="Graphics category"
            value={group}
            onChange={(event) => setGroup(event.target.value)}
          >
            <option value="">All categories ({graphicsCatalog.length})</option>
            {Array.from(
              new Set(graphicsCatalog.map((entry) => entry.group)),
            ).map((value) => (
              <option key={value}>{value}</option>
            ))}
          </select>
          <nav aria-label="Graphics">
            {matches.map(({ definition: item }) => (
              <button
                key={item.kind}
                aria-current={item === definition ? "true" : undefined}
                onClick={() => setKind(item.kind)}
              >
                {item.kind}
              </button>
            ))}
          </nav>
        </aside>
        {selected && definition ? (
          <article>
            <small>
              {selected.group} · {selected.access}
            </small>
            <h2>{definition.kind}</h2>
            <p>{selected.purpose}</p>
            <div className="graphics-controls">
              <ProjectPalette
                name={name}
                mode={mode}
                onChoose={(next) => {
                  setName(next);
                  setMode(projectPalettes[next].mode);
                }}
              />
              <label>
                Preview mode
                <select
                  value={mode}
                  onChange={(event) =>
                    setMode(event.target.value === "dark" ? "dark" : "light")
                  }
                >
                  <option value="light">Light</option>
                  <option value="dark">Dark</option>
                </select>
              </label>
            </div>
            <button
              className="graphics-create"
              onClick={() => createMachine(catalogProfile(name, mode))}
            >
              New machine with {name}
            </button>
            <div
              className="graphics-sample"
              data-project-theme={name}
              data-theme={mode}
              style={paletteStyle(theme)}
            >
              <definition.Render
                key={definition.kind}
                props={definition.defaultProps}
                context={{ mode: "designer", isSelected: false }}
                bindings={{}}
              />
            </div>
            <p>
              Design preview with default properties. Live values and child
              components require a configured view.
            </p>
            <h3>Bindings</h3>
            {definition.bindableProps.length
              ? definition.bindableProps.map((key) => (
                  <code key={key}>{key}</code>
                ))
              : "No direct bindings. Check the properties below."}
            <h3>Properties</h3>
            <table>
              <thead>
                <tr>
                  <th>Name</th>
                  <th>Type</th>
                  <th>Purpose</th>
                </tr>
              </thead>
              <tbody>
                {Object.entries(definition.propsSchema).map(([key, field]) => (
                  <tr key={key}>
                    <td>{key}</td>
                    <td>{field?.type}</td>
                    <td>{field?.label}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <details>
              <summary>View JSON starter</summary>
              <pre>
                {JSON.stringify(
                  {
                    id: "sample",
                    kind: definition.kind,
                    props: definition.defaultProps,
                    bindings: [],
                    children: [],
                  },
                  null,
                  2,
                )}
              </pre>
            </details>
          </article>
        ) : (
          <article>No graphics match this search.</article>
        )}
      </div>
    </main>
  );
}
