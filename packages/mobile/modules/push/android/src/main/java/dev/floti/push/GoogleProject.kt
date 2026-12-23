package dev.floti.push

/**
 * The Firebase project messages come through, from its Android app's
 * `google-services.json`. None of it is a secret: it ships in every such app.
 * While any is empty the switch says that push is not set up.
 */
internal object GoogleProject {
  /** `project_info.project_id` */
  const val PROJECT_ID = "floti-683ec"

  /** `client[].client_info.mobilesdk_app_id` */
  const val APPLICATION_ID = "1:44335382964:android:b38a7f25d4216077beb2e1"

  /** `client[].api_key[].current_key` */
  const val API_KEY = "AIzaSyCmICq7rz45oRE5qNIJjyAKEZrg7JkI7kU"

  /** `project_info.project_number` */
  const val SENDER_ID = "44335382964"

  val isFilledIn: Boolean
    get() = listOf(PROJECT_ID, APPLICATION_ID, API_KEY, SENDER_ID).none { it.isEmpty() }
}
