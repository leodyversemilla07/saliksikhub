import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import JournalLayout from '@/layouts/JournalLayout';

export default function Register() {
    return (
        <JournalLayout journal={null} title="Create an account">
            <h1 className="mb-8 font-serif text-5xl">Create an account</h1>
            <Form
                action="/register"
                method="post"
                transform={(data) => ({
                    ...data,
                    data_collection: data.data_collection === '1',
                    notifications: data.notifications === '1',
                    review_requests: data.review_requests === '1',
                })}
                resetOnError={['password', 'password_confirmation']}
                className="grid max-w-2xl gap-5 sm:grid-cols-2"
            >
                {({ errors, processing }) => (
                    <>
                        <AccountField
                            name="firstname"
                            label="First name"
                            autoComplete="given-name"
                            required
                            error={errors.firstname}
                        />
                        <AccountField
                            name="lastname"
                            label="Last name"
                            autoComplete="family-name"
                            required
                            error={errors.lastname}
                        />
                        <AccountField
                            name="username"
                            label="Username"
                            autoComplete="username"
                            required
                            error={errors.username}
                        />
                        <AccountField
                            name="email"
                            label="Email"
                            type="email"
                            autoComplete="email"
                            required
                            error={errors.email}
                        />
                        <AccountField name="affiliation" label="Affiliation" error={errors.affiliation} />
                        <AccountField name="country" label="Country" error={errors.country} />
                        <AccountField name="orcid_id" label="ORCID iD" error={errors.orcid_id} />
                        <label className="grid gap-2 text-sm">
                            Register as
                            <select className="rounded-md border bg-background px-3" name="role" defaultValue="author">
                                <option value="author">Author</option>
                                <option value="reviewer">Reviewer</option>
                            </select>
                            {errors.role && (
                                <span className="text-destructive" role="alert">
                                    {errors.role}
                                </span>
                            )}
                        </label>
                        <AccountField
                            name="password"
                            label="Password"
                            type="password"
                            autoComplete="new-password"
                            minLength={8}
                            required
                            error={errors.password}
                        />
                        <AccountField
                            name="password_confirmation"
                            label="Confirm password"
                            type="password"
                            autoComplete="new-password"
                            minLength={8}
                            required
                            error={errors.password_confirmation}
                        />
                        <div className="space-y-2 sm:col-span-2">
                            <label className="block text-sm">
                                <input name="data_collection" type="checkbox" value="1" /> Allow data collection
                            </label>
                            <label className="block text-sm">
                                <input name="notifications" type="checkbox" value="1" defaultChecked /> Send
                                notifications
                            </label>
                            <label className="block text-sm">
                                <input name="review_requests" type="checkbox" value="1" defaultChecked /> Send review
                                requests
                            </label>
                        </div>
                        <div className="flex items-center gap-5 sm:col-span-2">
                            <Button disabled={processing} type="submit">
                                Create account
                            </Button>
                            <Link href="/login" className="text-sm underline">
                                Already registered?
                            </Link>
                        </div>
                    </>
                )}
            </Form>
        </JournalLayout>
    );
}
