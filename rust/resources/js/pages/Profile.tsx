import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout from '@/layouts/JournalLayout';

type ProfileAccount = {
    firstname: string | null;
    lastname: string | null;
    username: string | null;
    email: string;
    email_verified_at: string | null;
    affiliation: string | null;
    country: string | null;
    orcid_id: string | null;
    data_collection: boolean;
    notifications: boolean;
    review_requests: boolean;
    email_notification_enabled: boolean;
    role: string;
};

const preferences = [
    ['email_notification_enabled', 'Email notifications'],
    ['notifications', 'Journal announcements'],
    ['review_requests', 'Review invitations'],
    ['data_collection', 'Allow data collection'],
] as const;

export default function Profile({
    account,
    expertises,
    selected,
    avatarUrl,
    status,
}: {
    account: ProfileAccount;
    expertises: { id: number; name: string }[];
    selected: number[];
    avatarUrl: string | null;
    status?: string;
}) {
    return (
        <JournalLayout journal={null} title="Profile">
            <Link href="/dashboard" className="text-sm underline">
                Dashboard
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">Profile</h1>
            {status && (
                <p className="mb-6 rounded-md border px-4 py-3 text-sm" role="status">
                    {status}
                </p>
            )}
            <Link href="/user/two-factor-authentication" className="mb-6 inline-block text-sm underline">
                Two-factor authentication
            </Link>
            <div className="grid max-w-3xl gap-6">
                <Card>
                    <CardHeader>
                        <CardTitle>Profile photo</CardTitle>
                    </CardHeader>
                    <CardContent className="grid gap-4">
                        {avatarUrl && (
                            <img
                                className="size-20 rounded-full object-cover"
                                src={avatarUrl}
                                alt="Your profile photo"
                            />
                        )}
                        <Form action="/profile/avatar" method="post" resetOnSuccess={['avatar']} className="grid gap-4">
                            {({ errors, processing }) => (
                                <>
                                    <AccountField
                                        name="avatar"
                                        label="Image (up to 2 MB)"
                                        type="file"
                                        accept="image/png,image/jpeg,image/webp,image/gif"
                                        required
                                        error={errors.avatar}
                                    />
                                    <Button type="submit" className="w-fit" variant="outline" disabled={processing}>
                                        Upload photo
                                    </Button>
                                </>
                            )}
                        </Form>
                    </CardContent>
                </Card>
                <Card>
                    <CardHeader>
                        <CardTitle>Personal information</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <Form
                            action="/profile"
                            method="patch"
                            transform={(data) => ({ ...data, expertises: data.expertises ?? [] })}
                            resetOnSuccess={['current_password']}
                            className="grid gap-5"
                        >
                            {({ errors, processing }) => (
                                <>
                                    <div className="grid gap-4 sm:grid-cols-2">
                                        <AccountField
                                            name="firstname"
                                            label="First name"
                                            autoComplete="given-name"
                                            required
                                            defaultValue={account.firstname ?? ''}
                                            error={errors.firstname}
                                        />
                                        <AccountField
                                            name="lastname"
                                            label="Last name"
                                            autoComplete="family-name"
                                            required
                                            defaultValue={account.lastname ?? ''}
                                            error={errors.lastname}
                                        />
                                    </div>
                                    <AccountField
                                        name="username"
                                        label="Username"
                                        autoComplete="username"
                                        defaultValue={account.username ?? ''}
                                        error={errors.username}
                                    />
                                    <AccountField
                                        name="email"
                                        label="Email"
                                        type="email"
                                        autoComplete="email"
                                        required
                                        defaultValue={account.email}
                                        error={errors.email}
                                    />
                                    {!account.email_verified_at && (
                                        <Link href="/verify-email" className="text-sm underline">
                                            Verify your email address
                                        </Link>
                                    )}
                                    <AccountField
                                        name="current_password"
                                        label="Current password (required to change email)"
                                        type="password"
                                        autoComplete="current-password"
                                        error={errors.current_password}
                                    />
                                    <AccountField
                                        name="affiliation"
                                        label="Affiliation"
                                        defaultValue={account.affiliation ?? ''}
                                        error={errors.affiliation}
                                    />
                                    <div className="grid gap-4 sm:grid-cols-2">
                                        <AccountField
                                            name="country"
                                            label="Country"
                                            defaultValue={account.country ?? ''}
                                            error={errors.country}
                                        />
                                        <AccountField
                                            name="orcid_id"
                                            label="ORCID iD"
                                            defaultValue={account.orcid_id ?? ''}
                                            error={errors.orcid_id}
                                        />
                                    </div>
                                    <fieldset className="grid gap-4 border-t pt-4 sm:grid-cols-2">
                                        <legend className="text-sm font-semibold">Preferences</legend>
                                        {preferences.map(([key, label]) => (
                                            <label key={key} className="grid gap-2 text-sm">
                                                {label}
                                                <select
                                                    name={key}
                                                    defaultValue={account[key] ? '1' : '0'}
                                                    className="rounded-md border bg-background px-3 py-2"
                                                >
                                                    <option value="1">On</option>
                                                    <option value="0">Off</option>
                                                </select>
                                            </label>
                                        ))}
                                    </fieldset>
                                    <fieldset className="grid gap-3 border-t pt-4 sm:grid-cols-2">
                                        <legend className="text-sm font-semibold">Areas of expertise</legend>
                                        {expertises.map((expertise) => (
                                            <label key={expertise.id} className="flex items-center gap-2 text-sm">
                                                <input
                                                    type="checkbox"
                                                    name="expertises[]"
                                                    value={expertise.id}
                                                    defaultChecked={selected.includes(expertise.id)}
                                                />
                                                {expertise.name}
                                            </label>
                                        ))}
                                        {errors.expertises && (
                                            <span className="text-destructive" role="alert">
                                                {errors.expertises}
                                            </span>
                                        )}
                                    </fieldset>
                                    <Button type="submit" className="w-fit" disabled={processing}>
                                        Save profile
                                    </Button>
                                </>
                            )}
                        </Form>
                    </CardContent>
                </Card>
                <Card>
                    <CardHeader>
                        <CardTitle>Change password</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <Form action="/user/password" method="put" resetOnSuccess className="grid gap-4">
                            {({ errors, processing }) => (
                                <>
                                    <AccountField
                                        name="current_password"
                                        label="Current password"
                                        type="password"
                                        autoComplete="current-password"
                                        required
                                        error={errors.current_password}
                                    />
                                    <AccountField
                                        name="password"
                                        label="New password"
                                        type="password"
                                        autoComplete="new-password"
                                        minLength={8}
                                        required
                                        error={errors.password}
                                    />
                                    <AccountField
                                        name="password_confirmation"
                                        label="Confirm new password"
                                        type="password"
                                        autoComplete="new-password"
                                        minLength={8}
                                        required
                                    />
                                    <Button type="submit" className="w-fit" disabled={processing}>
                                        Change password
                                    </Button>
                                </>
                            )}
                        </Form>
                    </CardContent>
                </Card>
                {account.role !== 'super_admin' && (
                    <Card>
                        <CardHeader>
                            <CardTitle>Delete account</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <Form
                                action="/profile"
                                method="delete"
                                resetOnError={['password']}
                                onBefore={() => window.confirm('Permanently delete your account?')}
                                className="grid gap-4"
                            >
                                {({ errors, processing }) => (
                                    <>
                                        <p className="text-sm text-muted-foreground">
                                            Accounts with journal records must be retained.
                                        </p>
                                        <AccountField
                                            name="password"
                                            label="Current password"
                                            type="password"
                                            autoComplete="current-password"
                                            required
                                            error={errors.password}
                                        />
                                        <Button
                                            type="submit"
                                            variant="destructive"
                                            className="w-fit"
                                            disabled={processing}
                                        >
                                            Delete my account
                                        </Button>
                                    </>
                                )}
                            </Form>
                        </CardContent>
                    </Card>
                )}
            </div>
        </JournalLayout>
    );
}
