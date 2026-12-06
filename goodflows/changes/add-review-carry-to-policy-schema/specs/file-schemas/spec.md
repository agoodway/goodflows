## ADDED Requirements

### Requirement: The review-policy schema lists review.carry
Refs: D1, G1, A1
`goodflows schema show review-policy/1` SHALL list `review` among the sections. Its template SHALL hold `[review]` with `carry = "identical_diff"`, and its field rules SHALL say that `review.carry` is `identical_diff` or `unchanged_items`, defaults to `identical_diff`, and that any other value or a null is refused on `policy.review.carry` with `must be identical_diff or unchanged_items`.
