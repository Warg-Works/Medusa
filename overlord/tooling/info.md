# Information Directory 

Project profile, resume cursor, and implementation log.

## Contents

- [Project Information](#project-information-form)
  - [Project Status](#project-status)
  - [Project Info](#project-info)
- [Resume Cursor](#resume-cursor)
  - [Step Checklist](#step-checklist)
- [Workflow Records](#workflow-records)
- [Log Format](#log-format)
- [Implementation Log](#log)

## Project Information Form

### Project Status
- [x] New
- [ ] Established

### Project Info
- Project Name: Medusa
- Audience: Application and library authors, compiler and backend maintainers, numerical and graphics developers, runtime and UI maintainers, integrators and release engineers
- Project Purpose: A statically typed systems language, with its toolchain and runtime, for host applications, native user interfaces, numerical computing and shaders. The compiler checks ownership, shapes and device access before scheduling work.
- Tech Stack: Rust, C++, MLIR and LLVM 23.1, CUDA driver API (from the user's draft). TypeScript with Astro for the website and TypeScript for the VS Code extension (D-24)
- Reference documents: docs/Medusa_Technical_Specification.md (draft 0.7.5), docs/Medusa_Verification_Review.md, docs/verification/, docs/style-guide-original.png, assets/Design.txt

## Resume Cursor

Use Active, Blocked, or Complete. Record one next action and the workspace-relative step file. Check off each completed substep.

- Session type: New Project
- Workflow:
- Current step and substep: 3.3
- Step file: overlord/3_development_loop/3_tasks/skills.md
- Status: Active
- Last confirmed decision: Bug hunt in M2: failed.
- Next action: Hunts of module M2 failed 2 times, and from 2 on (failed_hunts in overlord/_config/limits.json, one fewer on the light path) the approval of 3.6-hunt is auto, so go on without the user with the recommended choice, which Overlord records: add a task for each bug that the last hunt found (overlord/docs/reviews/M2.md), best in a new feature 'Fix: ...', and hunt again. Only when all that it found is small enough for the Backlog, put it there and record the hunt with hunt --id M2 --outcome passed --markdown WHY.
- Skipped steps or substeps:

### Step Checklist

- [x] [Stage 1: Intake](../1_intake/skills.md)
  - [x] [1.1 Determine project status](../1_intake/1_determine_project_status/skills.md)
  - [x] [1.2 Project brief and level of the specification](../1_intake/2_project_brief/skills.md)
  - [x] [1.3 Interview, purpose and functional requirements](../1_intake/3_functional_requirements/skills.md)
  - [x] [1.4 Quality requirements, limits and risks](../1_intake/4_nonfunctional_requirements/skills.md)
  - [x] [1.5 Confirm requirements](../1_intake/5_confirm_scope/skills.md)
- [x] [Stage 2: Architecture and Planning](../2_architecture_and_planning/skills.md)
  - [x] [2.1 Map the main user flows](../2_architecture_and_planning/1_user_flows/skills.md)
  - [x] [2.2 Define high-level architecture](../2_architecture_and_planning/2_high_level_architecture/skills.md)
  - [x] [2.3 Define modules and interfaces](../2_architecture_and_planning/3_modules_and_interfaces/skills.md)
  - [x] [2.4 Define APIs and schemas](../2_architecture_and_planning/4_api_and_schemas/skills.md)
  - [x] [2.5 Style guide](../2_architecture_and_planning/5_ui_and_ux/skills.md)
  - [x] [2.6 Build the roadmap](../2_architecture_and_planning/6_roadmap/skills.md)
  - [x] [2.7 Set up the project](../2_architecture_and_planning/7_set_up_project/skills.md)
- [ ] [Stage 3: Development Loop](../3_development_loop/skills.md)
- [ ] [Stage 4: Finalization](../4_finalization/skills.md)
  - [ ] [4.1 Run the full test suite](../4_finalization/1_full_test_suite/skills.md)
  - [ ] [4.2 Fix and retest failures](../4_finalization/2_fix_and_retest/skills.md)
  - [ ] [4.3 Validate against scope](../4_finalization/3_validate_against_scope/skills.md)
- [ ] [Stage 5: Handoff and Deployment](../5_handoff_and_deployment/skills.md)
  - [ ] [5.1 Prepare the deliverable](../5_handoff_and_deployment/1_prepare_deliverable/skills.md)
  - [ ] [5.2 Verify in the target environment](../5_handoff_and_deployment/2_verify_target_environment/skills.md)
  - [ ] [5.3 Hand it over](../5_handoff_and_deployment/3_hand_over/skills.md)

## Workflow Records

- [Established Session Notes](../docs/established-session-notes.md)
- Specification: `docs/specification.md`, and style guide: `docs/style-guide.md`, in the project's own folder
- [Requirements and Scope](../docs/requirements-and-scope.md)
- [Design Record](../docs/design-record.md)
- [Test Results](../docs/test-results.md)
- [Validation Results](../docs/validation-results.md)
- [Handoff](../docs/handoff.md)
- [Roadmap](../docs/roadmap.md)
- [Feedback](../docs/feedback.md)
- [Architecture graph](graph.md) and component pages: `overlord/docs/map/`
- Check logs, one per module: `overlord/docs/checks/<module id>.md`
- Scope, design and results of earlier releases: `overlord/docs/releases/v<version>/`

## Log Format
For changes outside the development loop. Check logs and commits already record Stage 3.

Date | Step | Files or modules | Change and reason | Checks | References

## Log

<!-- overlord:require-specification -->

<!-- overlord:shown a136a2affa3a5b39 -->

<!-- overlord:require-checks -->
