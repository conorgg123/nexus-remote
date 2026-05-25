# Contributing to Nexus Remote

Thank you for your interest in contributing to Nexus Remote! This document provides guidelines and instructions for contributing.

## Table of Contents

- [Code of Conduct](#code-of-conduct)
- [Getting Started](#getting-started)
- [Development Workflow](#development-workflow)
- [Coding Standards](#coding-standards)
- [Commit Guidelines](#commit-guidelines)
- [Pull Request Process](#pull-request-process)

## Code of Conduct

Be respectful, inclusive, and professional. We're building something to help developers work better.

## Getting Started

### Prerequisites

| Tool | Version | Purpose |
|------|---------|---------|
| Rust | 1.75+ | Host daemon |
| Flutter | 3.16+ | Mobile client |
| Go | 1.21+ | Servers |
| Docker | Latest | Self-hosting |

### Environment Setup

```bash
# Clone the repository
git clone https://github.com/conorgg123/nexus-remote.git
cd nexus-remote

# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup component add clippy rustfmt

# Install Flutter
# Follow: https://docs.flutter.dev/get-started/install

# Install Go
# Follow: https://go.dev/doc/install
```

## Development Workflow

### Branch Naming

```
feature/XXX-description   # New features (XXX = task number)
fix/XXX-description       # Bug fixes
docs/description          # Documentation only
chore/description         # Maintenance tasks
```

### Example

```bash
git checkout -b feature/016-noise-protocol
# ... make changes ...
git commit -m "feat: implement Noise Protocol XX handshake"
git push origin feature/016-noise-protocol
```

## Coding Standards

### Rust (Host Daemon)

```bash
# Format code
cargo fmt

# Run linter
cargo clippy -- -D warnings

# Run tests
cargo test
```

### Flutter (Mobile)

```bash
# Format code
dart format .

# Run analyzer
flutter analyze

# Run tests
flutter test
```

### Go (Servers)

```bash
# Format code
go fmt ./...

# Run linter
golangci-lint run

# Run tests
go test ./...
```

## Commit Guidelines

We use [Conventional Commits](https://www.conventionalcommits.org/):

| Type | Description |
|------|-------------|
| `feat` | New feature |
| `fix` | Bug fix |
| `docs` | Documentation only |
| `style` | Code style (formatting, etc.) |
| `refactor` | Code refactoring |
| `test` | Adding tests |
| `chore` | Maintenance tasks |

### Format

```
<type>(<scope>): <description>

[optional body]

[optional footer]
```

### Examples

```
feat(host): add DXGI screen capture for Windows
fix(mobile): resolve gesture conflict in trackpad mode
docs: update README with installation steps
```

## Pull Request Process

1. **Create a branch** from `develop`
2. **Make your changes** following coding standards
3. **Write/update tests** for your changes
4. **Run all checks** (format, lint, test)
5. **Create a PR** to `develop`
6. **Request review** from the other developer
7. **Address feedback** if any
8. **Squash and merge** once approved

### PR Template

```markdown
## Description
Brief description of changes

## Task Reference
Task #XXX from the plan

## Type of Change
- [ ] Feature
- [ ] Bug fix
- [ ] Documentation
- [ ] Refactor

## Testing
Describe how you tested the changes

## Checklist
- [ ] Code follows project style
- [ ] Tests pass locally
- [ ] Documentation updated
```

## Questions?

Open an issue with the `question` label.

---

*Happy coding!* 🚀
