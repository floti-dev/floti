import { withMainActivity } from 'expo/config-plugins'

const KEEPS = `
  // A link that comes while JavaScript still starts is dropped by React
  // Native. The app asks for its activity's when it is ready.
  override fun onNewIntent(intent: Intent) {
    setIntent(intent)
    super.onNewIntent(intent)
  }
`

/** Has a link open its page also where the system had ended the app's process and kept its task. */
export default function withLinks(config) {
  return withMainActivity(config, (main) => {
    const { contents } = main.modResults
    if (contents.includes('onNewIntent')) return main
    const start = /class MainActivity : ReactActivity\(\) \{\n/
    if (!start.test(contents)) throw new Error('MainActivity is not as this plugin knows it')
    main.modResults.contents = contents
      .replace(start, (line) => line + KEEPS.slice(1) + '\n')
      .replace('import android.os.Build\n', 'import android.content.Intent\nimport android.os.Build\n')
    return main
  })
}
