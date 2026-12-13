import { Form, Link } from '@inertiajs/react';
import { useState } from 'react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

type Plan = {
    id: number;
    name: string;
    description: string | null;
    cost_minor: number;
    currency: string;
    duration_months: number;
    subscription_type: 'individual' | 'institutional';
    format_online: boolean;
    format_print: boolean;
    is_active: boolean;
    self_service: boolean;
};

type Subscription = {
    id: number;
    plan: string;
    kind: Plan['subscription_type'];
    holder: string | null;
    institution: string | null;
    date_start: string;
    date_end: string;
    status: string;
    payment_refunded: boolean;
    ip_ranges: string | null;
};

const fieldClass = 'w-full rounded-md border bg-background px-3 py-2';

function Networks({ ranges, error }: { ranges?: string | null; error?: string }) {
    let initial = '';
    if (ranges) {
        try {
            const decoded: unknown = JSON.parse(ranges);
            initial = Array.isArray(decoded) ? decoded.filter((range) => typeof range === 'string').join('\n') : ranges;
        } catch {
            initial = ranges;
        }
    }
    return (
        <label className="grid gap-2 text-sm sm:col-span-2">
            Institution IP ranges
            <textarea className={fieldClass} name="networks" defaultValue={initial} maxLength={8000} rows={3} />
            <span className="text-muted-foreground">Enter one address, CIDR block, or address range per line.</span>
            {error && (
                <span className="text-destructive" role="alert">
                    {error}
                </span>
            )}
        </label>
    );
}

function PlanForm({ path, plan }: { path: string; plan?: Plan }) {
    const [kind, setKind] = useState<Plan['subscription_type']>(plan?.subscription_type ?? 'individual');
    return (
        <Form action={path} method={plan ? 'put' : 'post'} className="grid gap-4 sm:grid-cols-2">
            {({ errors, processing }) => (
                <>
                    <AccountField
                        name="name"
                        label="Plan name"
                        required
                        maxLength={120}
                        defaultValue={plan?.name}
                        error={errors.name}
                    />
                    {!plan && (
                        <label className="grid content-start gap-2 text-sm">
                            Plan type
                            <select
                                name="subscription_type"
                                className={fieldClass}
                                value={kind}
                                onChange={(event) =>
                                    setKind(event.target.value === 'institutional' ? 'institutional' : 'individual')
                                }
                            >
                                <option value="individual">Individual</option>
                                <option value="institutional">Institutional</option>
                            </select>
                            {errors.subscription_type && (
                                <span role="alert" className="text-destructive">
                                    {errors.subscription_type}
                                </span>
                            )}
                        </label>
                    )}
                    <AccountField
                        name="price"
                        label="Price"
                        type="number"
                        required
                        min={0}
                        max={99999999.99}
                        step="0.01"
                        defaultValue={((plan?.cost_minor ?? 0) / 100).toFixed(2)}
                        error={errors.price}
                    />
                    <AccountField
                        name="currency"
                        label="Currency code"
                        required
                        minLength={3}
                        maxLength={3}
                        defaultValue={plan?.currency ?? 'PHP'}
                        error={errors.currency}
                    />
                    <AccountField
                        name="duration_months"
                        label="Term in months"
                        type="number"
                        required
                        min={1}
                        max={120}
                        defaultValue={String(plan?.duration_months ?? 12)}
                        error={errors.duration_months}
                    />
                    <label className="grid gap-2 text-sm sm:col-span-2">
                        Description
                        <textarea
                            name="description"
                            className={fieldClass}
                            rows={2}
                            maxLength={1000}
                            defaultValue={plan?.description ?? ''}
                        />
                        {errors.description && (
                            <span role="alert" className="text-destructive">
                                {errors.description}
                            </span>
                        )}
                    </label>
                    <div className="flex flex-wrap gap-4 text-sm sm:col-span-2">
                        <label className="flex items-center gap-2">
                            <input
                                type="checkbox"
                                name="format_online"
                                value="1"
                                defaultChecked={plan?.format_online ?? true}
                            />
                            Online access
                        </label>
                        <label className="flex items-center gap-2">
                            <input
                                type="checkbox"
                                name="format_print"
                                value="1"
                                defaultChecked={plan?.format_print ?? false}
                            />
                            Print
                        </label>
                        <label className="flex items-center gap-2">
                            <input
                                type="checkbox"
                                name="is_active"
                                value="1"
                                defaultChecked={plan?.is_active ?? true}
                            />
                            Accept new subscriptions
                        </label>
                        {errors.format_online && (
                            <span role="alert" className="text-destructive">
                                {errors.format_online}
                            </span>
                        )}
                        {kind === 'individual' && (
                            <label className="flex items-center gap-2">
                                <input
                                    type="checkbox"
                                    name="self_service"
                                    value="1"
                                    defaultChecked={plan?.self_service ?? false}
                                />
                                Allow readers to buy this plan online
                            </label>
                        )}
                        {errors.self_service && (
                            <span className="text-destructive" role="alert">
                                {errors.self_service}
                            </span>
                        )}
                    </div>
                    <Button className="justify-self-start" type="submit" disabled={processing}>
                        {plan ? 'Save plan' : 'Create plan'}
                    </Button>
                </>
            )}
        </Form>
    );
}

export default function AdminSubscriptions({
    journal,
    plans,
    unscoped,
    institutions,
    subscriptions,
    page,
    lastPage,
    today,
}: {
    journal: Journal;
    plans: Plan[];
    unscoped: Plan[];
    institutions: { id: number; name: string }[];
    subscriptions: Subscription[];
    page: number;
    lastPage: number;
    today: string;
}) {
    const path = `/admin/journals/${journal.id}`;
    const [planId, setPlanId] = useState('');
    const available = plans.filter((plan) => plan.is_active);
    const selected = available.find((plan) => String(plan.id) === planId);

    return (
        <JournalLayout journal={journal} title="Subscriptions">
            <Link href="/admin" className="text-sm underline">
                Journal administration
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">Subscriptions</h1>
            <div className="grid gap-8 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
                <section className="flex flex-col gap-4" aria-labelledby="subscriber-heading">
                    <h2 id="subscriber-heading" className="font-serif text-3xl">
                        Subscribers
                    </h2>
                    <Card>
                        <CardHeader>
                            <CardTitle>Grant access</CardTitle>
                        </CardHeader>
                        <CardContent>
                            {available.length ? (
                                <Form
                                    action={`${path}/subscriptions`}
                                    method="post"
                                    resetOnSuccess={['email', 'networks', 'institution_id', 'date_end']}
                                    className="grid gap-4 sm:grid-cols-2"
                                >
                                    {({ processing, errors }) => (
                                        <>
                                            <label className="grid gap-2 text-sm sm:col-span-2">
                                                Plan
                                                <select
                                                    name="plan_id"
                                                    className={fieldClass}
                                                    required
                                                    value={planId}
                                                    onChange={(event) => setPlanId(event.target.value)}
                                                >
                                                    <option value="">Choose a plan</option>
                                                    {available.map((plan) => (
                                                        <option key={plan.id} value={plan.id}>
                                                            {plan.name} ({plan.subscription_type})
                                                        </option>
                                                    ))}
                                                </select>
                                                {errors.plan_id && (
                                                    <span role="alert" className="text-destructive">
                                                        {errors.plan_id}
                                                    </span>
                                                )}
                                            </label>
                                            {selected?.subscription_type === 'individual' && (
                                                <AccountField
                                                    name="email"
                                                    type="email"
                                                    label="Subscriber email"
                                                    required
                                                    error={errors.email}
                                                />
                                            )}
                                            {selected?.subscription_type === 'institutional' && (
                                                <>
                                                    <label className="grid gap-2 text-sm sm:col-span-2">
                                                        Institution
                                                        <select
                                                            name="institution_id"
                                                            className={fieldClass}
                                                            required
                                                            defaultValue=""
                                                        >
                                                            <option value="">Choose an institution</option>
                                                            {institutions.map((item) => (
                                                                <option key={item.id} value={item.id}>
                                                                    {item.name}
                                                                </option>
                                                            ))}
                                                        </select>
                                                        {errors.institution_id && (
                                                            <span role="alert" className="text-destructive">
                                                                {errors.institution_id}
                                                            </span>
                                                        )}
                                                    </label>
                                                    <Networks error={errors.networks} />
                                                </>
                                            )}
                                            <AccountField
                                                name="date_start"
                                                label="Start date (UTC)"
                                                type="date"
                                                required
                                                defaultValue={today}
                                                error={errors.date_start}
                                            />
                                            <AccountField
                                                name="date_end"
                                                label="End date (defaults to plan term)"
                                                type="date"
                                                error={errors.date_end}
                                            />
                                            <Button
                                                type="submit"
                                                disabled={processing || !selected}
                                                className="justify-self-start"
                                            >
                                                Grant subscription
                                            </Button>
                                        </>
                                    )}
                                </Form>
                            ) : (
                                <p className="text-sm text-muted-foreground">Create a plan to grant a subscription.</p>
                            )}
                        </CardContent>
                    </Card>
                    {!subscriptions.length && (
                        <p className="text-sm text-muted-foreground">No subscriptions on this page.</p>
                    )}
                    {subscriptions.map((subscription) => (
                        <Card key={subscription.id}>
                            <CardHeader>
                                <CardTitle>
                                    {subscription.holder ?? subscription.institution ?? 'Unassigned subscriber'}
                                </CardTitle>
                                <p className="text-sm text-muted-foreground">
                                    {subscription.plan} · Starts {subscription.date_start}
                                    {subscription.status === 'active' && subscription.date_end < today && ' · Expired'}
                                    {subscription.status === 'active' &&
                                        subscription.date_start > today &&
                                        ' · Scheduled'}
                                    {subscription.payment_refunded && ' · Payment refunded'}
                                </p>
                            </CardHeader>
                            <CardContent>
                                <Form
                                    action={`${path}/subscriptions/${subscription.id}`}
                                    method="put"
                                    className="grid gap-4 sm:grid-cols-2"
                                >
                                    {({ errors, processing }) => (
                                        <>
                                            <AccountField
                                                name="date_end"
                                                label="End date (UTC)"
                                                type="date"
                                                required
                                                defaultValue={subscription.date_end}
                                                error={errors.date_end}
                                            />
                                            <label className="grid content-start gap-2 text-sm">
                                                Status
                                                <select
                                                    name="status"
                                                    className={fieldClass}
                                                    defaultValue={subscription.status}
                                                >
                                                    <option value="active">Active</option>
                                                    <option value="pending">Pending</option>
                                                    <option value="suspended">Suspended</option>
                                                    <option value="cancelled">Cancelled</option>
                                                    <option value="expired">Expired</option>
                                                </select>
                                                {errors.status && (
                                                    <span role="alert" className="text-destructive">
                                                        {errors.status}
                                                    </span>
                                                )}
                                            </label>
                                            {subscription.kind === 'institutional' && (
                                                <Networks ranges={subscription.ip_ranges} error={errors.networks} />
                                            )}
                                            <Button
                                                type="submit"
                                                variant="outline"
                                                disabled={processing}
                                                className="justify-self-start"
                                            >
                                                Save subscription
                                            </Button>
                                        </>
                                    )}
                                </Form>
                            </CardContent>
                        </Card>
                    ))}
                    <PageNavigation
                        page={page}
                        lastPage={lastPage}
                        url={(next) => `${path}/subscriptions?page=${next}`}
                    />
                </section>
                <section className="flex flex-col gap-4" aria-labelledby="plans-heading">
                    <h2 id="plans-heading" className="font-serif text-3xl">
                        Plans
                    </h2>
                    <Card>
                        <CardHeader>
                            <CardTitle>New plan</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <PlanForm path={`${path}/subscription-plans`} />
                        </CardContent>
                    </Card>
                    {plans.map((plan) => (
                        <Card key={plan.id}>
                            <CardHeader>
                                <CardTitle>{plan.name}</CardTitle>
                                <p className="text-sm capitalize text-muted-foreground">{plan.subscription_type}</p>
                            </CardHeader>
                            <CardContent>
                                <PlanForm path={`${path}/subscription-plans/${plan.id}`} plan={plan} />
                            </CardContent>
                        </Card>
                    ))}
                    {unscoped.length > 0 && (
                        <Card>
                            <CardHeader>
                                <CardTitle>Unassigned legacy plans</CardTitle>
                            </CardHeader>
                            <CardContent className="grid gap-3">
                                {unscoped.map((plan) => (
                                    <Form
                                        key={plan.id}
                                        action={`${path}/legacy-subscription-plans/${plan.id}`}
                                        method="patch"
                                        className="flex flex-wrap items-center justify-between gap-2"
                                        onBefore={() =>
                                            window.confirm(
                                                `Assign ${plan.name} and its existing subscriptions to ${journal.name}?`,
                                            )
                                        }
                                    >
                                        {({ processing }) => (
                                            <>
                                                <span>{plan.name}</span>
                                                <Button type="submit" size="sm" variant="outline" disabled={processing}>
                                                    Assign to journal
                                                </Button>
                                            </>
                                        )}
                                    </Form>
                                ))}
                            </CardContent>
                        </Card>
                    )}
                </section>
            </div>
        </JournalLayout>
    );
}
