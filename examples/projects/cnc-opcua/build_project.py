"""Run inside CODESYS ScriptEngine with ORBIT_SOURCE and ORBIT_OUTPUT set."""
import os
from System import Guid

folder = os.environ["ORBIT_SOURCE"]
destination = os.environ["ORBIT_OUTPUT"]
if os.path.exists(destination):
    raise ValueError("Select a new output file to preserve existing projects")
template = os.path.join(os.environ["ORBIT_IDE"], "Templates", "Standard.project")
project = projects.open(template)
try:
    controller = next(obj for obj in project.get_children(True) if obj.is_device)
    controller.update(4096, "0000 0004", "3.5.22.60")
    application = project.active_application
    program = application.find("PLC_PRG", True)[0]
    with open(os.path.join(folder, "PLC_PRG.st")) as source:
        declaration, implementation = source.read().split("END_VAR")
    program.textual_declaration.replace(declaration + "END_VAR")
    program.textual_implementation.replace(implementation)
    application.create_symbol_config(False, True, Guid.Empty)
    application.build()
    application.generate_code()
    errors = [message.text for message in system.get_message_objects()
              if message.severity == Severity.Error]
    if errors:
        raise ValueError("\n".join(errors))
    project.save_as(destination)
finally:
    project.close()
