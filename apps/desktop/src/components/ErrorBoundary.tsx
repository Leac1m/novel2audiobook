import { Component, type ErrorInfo, type ReactNode } from 'react'
import { ErrorDisplay } from './ErrorDisplay'

interface Props {
  children: ReactNode
}

/** Catches render errors so a bug in one screen does not blank the whole window. */
export class ErrorBoundary extends Component<Props, { error: unknown }> {
  state = { error: null as unknown }

  static getDerivedStateFromError(error: unknown) {
    return { error }
  }

  componentDidCatch(error: unknown, info: ErrorInfo) {
    console.error('UI error', error, info.componentStack)
  }

  render() {
    if (this.state.error === null) return this.props.children
    return (
      <div className="p-6">
        <ErrorDisplay error={this.state.error} onRetry={() => this.setState({ error: null })} />
      </div>
    )
  }
}
