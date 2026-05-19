import { Plus } from "lucide-react";

const fields = [
  { name: "Problem", type: "markdown" },
  { name: "Priority", type: "select" },
  { name: "Acceptance criteria", type: "markdown" }
];

export function TemplatesView() {
  return (
    <section className="workspace-panel">
      <header className="workspace-panel__header">
        <div>
          <p>Ticket factory</p>
          <h2>Templates</h2>
        </div>
        <button className="icon-command" type="button" aria-label="Add template">
          <Plus size={16} />
        </button>
      </header>

      <div className="template-grid">
        <article className="template-card">
          <h3>Feature</h3>
          <p>Default state Todo, structured prompt sections, acceptance criteria.</p>
        </article>

        <article className="template-builder">
          <h3>Field builder</h3>
          <div className="field-list">
            {fields.map((field) => (
              <div className="field-row" key={field.name}>
                <span>{field.name}</span>
                <code>{field.type}</code>
              </div>
            ))}
          </div>
        </article>

        <article className="template-preview">
          <h3>Live preview</h3>
          <label>
            Title
            <input value="Build local board" readOnly />
          </label>
          <label>
            Problem
            <textarea value="Describe the user-visible change." readOnly />
          </label>
        </article>
      </div>
    </section>
  );
}
